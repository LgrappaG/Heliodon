// Heliodon (ProjectY) — Locked GPU Uniform Contracts (WGSL)
// Rule: 100% std140 / WebGPU 16-byte aligned. ZERO `vec3<f32>` inside uniform structs.
// Every struct here MUST mirror `contracts/gpu_uniforms.rs` byte-for-byte.

const MAX_LIGHTS: u32 = 4u;
const MAX_JOINTS: u32 = 64u;
const MAX_SCENE_SLOTS: u32 = 4u;

const SLOT_FLAG_SKINNED: u32      = 1u;
const SLOT_FLAG_MIRROR_X: u32     = 2u;
const SLOT_FLAG_SELECTED: u32     = 4u;
const SLOT_FLAG_MULTI_ACTIVE: u32 = 8u;

// Light kind enums (LightGpu.flags_and_meta.x)
const LIGHT_KIND_KEY: u32   = 0u;
const LIGHT_KIND_FILL: u32  = 1u;
const LIGHT_KIND_RIM: u32   = 2u;
const LIGHT_KIND_AREA: u32  = 3u;
const LIGHT_KIND_POINT: u32 = 4u;

// Light bitflags (LightGpu.flags_and_meta.y)
const LIGHT_FLAG_ENABLED: u32      = 1u;
const LIGHT_FLAG_MUTED: u32        = 2u;
const LIGHT_FLAG_SOLO: u32         = 4u;
const LIGHT_FLAG_CASTS_SHADOW: u32 = 8u;

// Material preset IDs (MaterialUniforms.material_flags.x)
const MATERIAL_PRESET_MATTE_CLAY: u32 = 0u;
const MATERIAL_PRESET_SKIN_SSS: u32   = 1u;
const MATERIAL_PRESET_METALLIC: u32   = 2u;
const MATERIAL_PRESET_FRESNEL: u32    = 3u;
const MATERIAL_PRESET_CUSTOM: u32     = 4u;
const MATERIAL_PRESET_TOON: u32       = 5u;
const MATERIAL_PRESET_HAIR: u32       = 6u;
const MATERIAL_PRESET_CLOTH: u32      = 7u;
const MATERIAL_PRESET_CERAMIC: u32    = 8u;
const MATERIAL_PRESET_MATCAP: u32     = 9u;

// Gobo mode IDs (LightRigUniforms.gobo_params.x)
const GOBO_MODE_OFF: u32     = 0u;
const GOBO_MODE_WINDOW: u32  = 1u;
const GOBO_MODE_BLINDS: u32  = 2u;
const GOBO_MODE_FOLIAGE: u32 = 3u;
const GOBO_MODE_ARCH: u32    = 4u;
const GOBO_MODE_CUSTOM: u32  = 5u;

// Material flags (MaterialUniforms.material_flags.w)
const MATERIAL_FLAG_PLANAR_SHADING: u32 = 1u;
const MATERIAL_FLAG_GROUND_PLANE: u32   = 2u;

// Tonemap modes (PostProcessUniforms.modes_packed.x)
const TONEMAP_NEUTRAL: u32 = 0u;
const TONEMAP_AGX: u32     = 1u;

// Value / Notan modes (PostProcessUniforms.modes_packed.y)
const VALUE_MODE_OFF: u32        = 0u;
const VALUE_MODE_REC709: u32     = 1u;
const VALUE_MODE_OKLAB_L: u32    = 2u;
const VALUE_MODE_NOTAN_2T: u32   = 3u;
const VALUE_MODE_NOTAN_3T: u32   = 4u;
const VALUE_MODE_NOTAN_5T: u32   = 5u;
const VALUE_MODE_SILHOUETTE: u32 = 6u;

// Post overlay flags (PostProcessUniforms.modes_packed.z)
const POST_OVERLAY_TERMINATOR: u32             = 1u;
const POST_OVERLAY_CALIBRATED_GRAY_FRAME: u32  = 2u;
const POST_OVERLAY_CALIBRATED_GRAY_BG: u32     = 4u;
const POST_OVERLAY_FLIP_H: u32                 = 8u;
const POST_OVERLAY_GIZMOS_ACTIVE: u32        = 16u;
const POST_OVERLAY_FORM_VS_CAST_SHADOW: u32  = 32u;

// Gizmo state flags (GizmoLightGpu.kind_state.y)
const GIZMO_STATE_SELECTED: u32   = 1u;
const GIZMO_STATE_HOVERED: u32    = 2u;
const GIZMO_STATE_DRAGGING: u32   = 4u;
const GIZMO_STATE_MUTED: u32      = 8u;
const GIZMO_STATE_SOLO: u32       = 16u;
const GIZMO_STATE_SHOW_GAUGE: u32 = 32u;

// Reference photo view modes (PostProcessUniforms.ref_modes.x)
const REF_VIEW_OFF: u32      = 0u;
const REF_VIEW_UNDERLAY: u32 = 1u;
const REF_VIEW_OVERLAY: u32  = 2u;
const REF_VIEW_DIPTYCH: u32  = 3u;

// Reference photo bitflags (PostProcessUniforms.ref_modes.y)
const REF_FLAG_FILTER_TOO: u32 = 1u;
const REF_FLAG_HAS_TEX: u32    = 2u;
const REF_FLAG_FLIP_H: u32     = 4u;

// 3D guide pass mode (GuideUniforms.guide_meta.x)
const GUIDE_PASS_FRONT: u32 = 0u;
const GUIDE_PASS_BACK: u32  = 1u;

// Rig tier (SkinningUniforms.skin_meta.y)
const RIG_TIER_STATIC_TURNTABLE: u32 = 0u;
const RIG_TIER_SKINNED_64: u32       = 1u;

// Skinning flags (SkinningUniforms.skin_meta.z)
const SKIN_FLAG_MIRROR_X: u32 = 1u;

// Total size: 256 bytes (16 * 16)
struct CameraUniforms {
    view_proj: mat4x4<f32>,       // offset 0   (64B)
    inv_view_proj: mat4x4<f32>,   // offset 64  (64B)
    view: mat4x4<f32>,            // offset 128 (64B)
    camera_pos_fov: vec4<f32>,    // offset 192 (16B): xyz=world_pos, w=fov_rad
    viewport_params: vec4<f32>,   // offset 208 (16B): x=w_px, y=h_px, z=1/w_px, w=1/h_px
    clip_and_proj: vec4<f32>,     // offset 224 (16B): x=near, y=far, z=is_ortho(0/1), w=focal_mm
    model_turntable: vec4<f32>,   // offset 240 (16B): x=yaw_rad, y=pitch_rad, z=roll_rad, w=dpr
};

// Total size: 64 bytes (4 * 16)
struct LightGpu {
    position_or_dir: vec4<f32>,     // offset 0  (16B): xyz=unit_dir(key/fill/rim) or world_pos(area/point), w=area_width_or_radius
    color_intensity: vec4<f32>,     // offset 16 (16B): xyz=linear_rgb, w=intensity_linear
    area_tangent_height: vec4<f32>, // offset 32 (16B): xyz=softbox_right_axis, w=area_height
    flags_and_meta: vec4<u32>,      // offset 48 (16B): x=kind, y=flags, z=kelvin_u32, w=reserved
};

// Total size: 528 bytes (33 * 16)
struct LightRigUniforms {
    key_light_view_proj: mat4x4<f32>, // offset 0   (64B)
    lights: array<LightGpu, 4>,       // offset 64  (256B)
    hdri_params: vec4<f32>,           // offset 320 (16B): x=rot_rad, y=intensity, z=ambient_floor, w=exposure_linear
    shadow_params: vec4<f32>,         // offset 336 (16B): x=map_size_px, y=normal_offset_bias, z=pcf_radius_texels, w=shadow_strength
    rig_counts: vec4<u32>,            // offset 352 (16B): x=active_count(1..4), y=solo_idx_or_max_u32, z=hdri_idx, w=tier_level(1|2)
    canvas_key_tint: vec4<f32>,       // offset 368 (16B): xyz=linear_rgb, w=strength(0..1)
    canvas_shadow_tint: vec4<f32>,    // offset 384 (16B): xyz=linear_rgb, w=reserved
    hemi_sky_intensity: vec4<f32>,    // offset 400 (16B): xyz=linear_sky_rgb, w=bounce_intensity
    hemi_ground_enabled: vec4<f32>,   // offset 416 (16B): xyz=linear_ground_rgb, w=enabled(0/1)
    blocker_params: vec4<f32>,        // offset 432 (16B): x=enabled(0/1), y=az_rad, z=el_rad, w=size
    gobo_proj: mat4x4<f32>,           // offset 448 (64B): scene-independent orthographic projection centered on origin
    gobo_params: vec4<f32>,           // offset 512 (16B): x=mode_f32(0=Off,1..5=active), y=scale, z=rotation_rad, w=softness_lod
};

// Total size: 96 bytes (6 * 16)
struct MaterialUniforms {
    base_color_roughness: vec4<f32>, // offset 0  (16B): xyz=linear_albedo, w=roughness
    surface_params: vec4<f32>,       // offset 16 (16B): x=metallic, y=sss_weight, z=sss_curvature_scale, w=fresnel_rim_weight
    sss_scatter_color: vec4<f32>,    // offset 32 (16B): xyz=linear_scatter_rgb, w=fresnel_power
    material_flags: vec4<u32>,       // offset 48 (16B): x=preset_id, y=has_albedo_tex, z=has_normal_tex, w=planar_and_ground_flags
    params0: vec4<f32>,              // offset 64 (16B): polymorphic per-preset primary params
    params1: vec4<f32>,              // offset 80 (16B): polymorphic per-preset secondary params
};

// Total size: 128 bytes (8 * 16)
struct PostProcessUniforms {
    backdrop_color_alpha: vec4<f32>,    // offset 0   (16B): xyz=linear_backdrop_rgb, w=transparent_export_flag(0/1)
    value_notan_params: vec4<f32>,      // offset 16  (16B): x=notan_threshold_bias, y=terminator_width_px, z=terminator_opacity, w=squint_amount
    terminator_color_squint: vec4<f32>, // offset 32  (16B): xyz=linear_terminator_rgb, w=squint_contrast_boost
    modes_packed: vec4<u32>,            // offset 48  (16B): x=tonemap_mode, y=value_mode, z=overlay_flags, w=output_needs_srgb_encode
    resolution_info: vec4<f32>,         // offset 64  (16B): x=w_px, y=h_px, z=1/w_px, w=1/h_px
    ref_params0: vec4<f32>,             // offset 80  (16B): x=opacity, y=split_pos, z=zoom, w=tex_aspect
    ref_params1: vec4<f32>,             // offset 96  (16B): x=pan_x, y=pan_y, z=viewport_aspect, w=reserved
    ref_modes: vec4<u32>,               // offset 112 (16B): x=view_mode, y=ref_flags, z=reserved0, w=reserved1
};

// Total size: 32 bytes (2 * 16)
struct DualQuat {
    real: vec4<f32>, // offset 0  (16B): unit rotation quaternion (x, y, z, w)
    dual: vec4<f32>, // offset 16 (16B): 0.5 * quat_mul(vec4(tx, ty, tz, 0.0), real)
};

// Total size: 2064 bytes (64*32 + 16)
struct SkinningUniforms {
    joint_dual_quats: array<DualQuat, 64>, // offset 0    (2048B)
    skin_meta: vec4<u32>,                  // offset 2048 (16B): x=joint_count, y=rig_tier, z=flags(SKIN_FLAG_*), w=reserved1
};

// Total size: 64 bytes (4 * 16)
struct GizmoLightGpu {
    world_pos_radius: vec4<f32>,  // offset 0  (16B): xyz=world_pos, w=world_radius
    color_alpha: vec4<f32>,       // offset 16 (16B): xyz=linear_rgb, w=opacity
    aim_dir_intensity: vec4<f32>, // offset 32 (16B): xyz=unit_aim_dir_toward_subject, w=intensity_norm(0..1)
    kind_state: vec4<u32>,        // offset 48 (16B): x=light_kind, y=state_flags, z=reserved0, w=reserved1
};

// Total size: 272 bytes (256 + 16)
struct GizmoUniforms {
    gizmos: array<GizmoLightGpu, 4>, // offset 0   (256B)
    gizmo_meta: vec4<u32>,           // offset 256 (16B): x=count(0..4), y=pass_mode(0=front,1=occluded_back), z=reserved0, w=reserved1
};

// Total size: 32 bytes (2 * 16)
struct GuideUniforms {
    guide_meta: vec4<u32>,   // offset 0  (16B): x=pass_mode(0=front,1=back), y=reserved0, z=reserved1, w=reserved2
    guide_params: vec4<f32>, // offset 16 (16B): x=front_alpha_scale, y=back_alpha_scale, z=depth_bias, w=reserved
};

// Total size: 144 bytes (9 * 16)
struct SlotTransformUniforms {
    model_matrix: mat4x4<f32>,  // offset 0   (64B)
    normal_matrix: mat4x4<f32>, // offset 64  (64B): upper 3x3 inverse-transpose padded to vec4 cols
    slot_flags: vec4<u32>,      // offset 128 (16B): x=flags(SLOT_FLAG_*), y=slot_index(0..3), z=reserved0, w=reserved1
};

// --- Stage 1: Key Light Depth Shadow Pass ---

@group(0) @binding(1) var<uniform> light_rig: LightRigUniforms;
@group(0) @binding(3) var<uniform> skinning: SkinningUniforms;
@group(0) @binding(4) var<uniform> slot_xform: SlotTransformUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) joint_indices: vec4<u32>,
    @location(5) joint_weights: vec4<f32>,
};

struct SkinnedVertex {
    pos: vec3<f32>,
    normal: vec3<f32>,
    tangent: vec4<f32>,
};

fn skin_dual_quat(
    pos: vec3<f32>,
    normal: vec3<f32>,
    tangent: vec4<f32>,
    joints: vec4<u32>,
    weights: vec4<f32>,
) -> SkinnedVertex {
    var qr: vec4<f32>;
    var qd: vec4<f32>;

    if (skinning.skin_meta.y == RIG_TIER_SKINNED_64) {
        let dq0 = skinning.joint_dual_quats[min(joints.x, 63u)];
        let dq1 = skinning.joint_dual_quats[min(joints.y, 63u)];
        let dq2 = skinning.joint_dual_quats[min(joints.z, 63u)];
        let dq3 = skinning.joint_dual_quats[min(joints.w, 63u)];

        // Mandatory antipodal hemisphere check: pick first active influence as reference.
        var ref_real = dq0.real;
        if (weights.x > 0.0) {
            ref_real = dq0.real;
        } else if (weights.y > 0.0) {
            ref_real = dq1.real;
        } else if (weights.z > 0.0) {
            ref_real = dq2.real;
        } else if (weights.w > 0.0) {
            ref_real = dq3.real;
        }

        let s0 = select(1.0, -1.0, dot(ref_real, dq0.real) < 0.0);
        let s1 = select(1.0, -1.0, dot(ref_real, dq1.real) < 0.0);
        let s2 = select(1.0, -1.0, dot(ref_real, dq2.real) < 0.0);
        let s3 = select(1.0, -1.0, dot(ref_real, dq3.real) < 0.0);

        let b_real = dq0.real * (weights.x * s0)
                   + dq1.real * (weights.y * s1)
                   + dq2.real * (weights.z * s2)
                   + dq3.real * (weights.w * s3);
        let b_dual = dq0.dual * (weights.x * s0)
                   + dq1.dual * (weights.y * s1)
                   + dq2.dual * (weights.z * s2)
                   + dq3.dual * (weights.w * s3);

        let len_r = length(b_real);
        let valid = len_r > 1e-6;
        let inv_len = 1.0 / max(len_r, 1e-6);
        qr = select(vec4<f32>(0.0, 0.0, 0.0, 1.0), b_real * inv_len, valid);
        qd = select(vec4<f32>(0.0, 0.0, 0.0, 0.0), b_dual * inv_len, valid);
    } else {
        let dq0 = skinning.joint_dual_quats[0];
        let len_r = length(dq0.real);
        let valid = len_r > 1e-6;
        let inv_len = 1.0 / max(len_r, 1e-6);
        qr = select(vec4<f32>(0.0, 0.0, 0.0, 1.0), dq0.real * inv_len, valid);
        qd = select(vec4<f32>(0.0, 0.0, 0.0, 0.0), dq0.dual * inv_len, valid);
    }

    let v_rot = pos + 2.0 * cross(qr.xyz, cross(qr.xyz, pos) + qr.w * pos);
    let t_vec = 2.0 * (qr.w * qd.xyz - qd.w * qr.xyz + cross(qr.xyz, qd.xyz));
    var skinned_pos = v_rot + t_vec;

    // Post-skinning X reflection for mirror_left (never baked into rigid DualQuats).
    if ((skinning.skin_meta.z & SKIN_FLAG_MIRROR_X) != 0u) {
        skinned_pos = vec3<f32>(-skinned_pos.x, skinned_pos.y, skinned_pos.z);
    }

    return SkinnedVertex(skinned_pos, normal, tangent);
}

@vertex
fn vs_shadow(in: VertexInput) -> @builtin(position) vec4<f32> {
    let skinned = skin_dual_quat(in.position, in.normal, in.tangent, in.joint_indices, in.joint_weights);
    let world_pos = (slot_xform.model_matrix * vec4<f32>(skinned.pos, 1.0)).xyz;
    return light_rig.key_light_view_proj * vec4<f32>(world_pos, 1.0);
}
