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

// --- Stage 2: Forward HDR + MRT Terminator Pass ---

const PI: f32 = 3.14159265;
const TAU: f32 = 6.2831853;

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(0) @binding(1) var<uniform> light_rig: LightRigUniforms;
@group(0) @binding(2) var<uniform> material: MaterialUniforms;
@group(0) @binding(3) var<uniform> skinning: SkinningUniforms;
@group(0) @binding(4) var<uniform> slot_xform: SlotTransformUniforms;

@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;
@group(1) @binding(2) var hdri_tex: texture_2d<f32>;
@group(1) @binding(3) var sss_lut_tex: texture_2d<f32>;
@group(1) @binding(4) var linear_sampler: sampler;
@group(1) @binding(5) var irrad_tex: texture_2d<f32>;
@group(1) @binding(6) var hdri_sampler: sampler;
@group(1) @binding(7) var gobo_tex: texture_2d<f32>;
@group(1) @binding(8) var matcap_tex: texture_2d<f32>;
@group(1) @binding(9) var gobo_matcap_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) joint_indices: vec4<u32>,
    @location(5) joint_weights: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
};

struct FragmentOut {
    @location(0) hdr_color: vec4<f32>,
    @location(1) shadow_masks: vec4<f32>,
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

    let n_rot = normal + 2.0 * cross(qr.xyz, cross(qr.xyz, normal) + qr.w * normal);
    var skinned_normal = normalize(select(vec3<f32>(0.0, 1.0, 0.0), n_rot, length(n_rot) > 1e-6));

    let tg_rot = tangent.xyz + 2.0 * cross(qr.xyz, cross(qr.xyz, tangent.xyz) + qr.w * tangent.xyz);
    var skinned_tangent = normalize(select(vec3<f32>(1.0, 0.0, 0.0), tg_rot, length(tg_rot) > 1e-6));

    // Post-skinning X reflection for mirror_left (never baked into rigid DualQuats).
    if ((skinning.skin_meta.z & SKIN_FLAG_MIRROR_X) != 0u) {
        skinned_pos = vec3<f32>(-skinned_pos.x, skinned_pos.y, skinned_pos.z);
        skinned_normal = vec3<f32>(-skinned_normal.x, skinned_normal.y, skinned_normal.z);
        skinned_tangent = vec3<f32>(-skinned_tangent.x, skinned_tangent.y, skinned_tangent.z);
    }

    return SkinnedVertex(skinned_pos, skinned_normal, vec4<f32>(skinned_tangent, tangent.w));
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let skinned = skin_dual_quat(in.position, in.normal, in.tangent, in.joint_indices, in.joint_weights);
    let world_pos4 = slot_xform.model_matrix * vec4<f32>(skinned.pos, 1.0);
    let n_mat = mat3x3<f32>(
        slot_xform.normal_matrix[0].xyz,
        slot_xform.normal_matrix[1].xyz,
        slot_xform.normal_matrix[2].xyz,
    );
    let m_mat = mat3x3<f32>(
        slot_xform.model_matrix[0].xyz,
        slot_xform.model_matrix[1].xyz,
        slot_xform.model_matrix[2].xyz,
    );
    let world_n_raw = n_mat * skinned.normal;
    let world_t_raw = m_mat * skinned.tangent.xyz;

    var out: VertexOutput;
    out.clip_pos = camera.view_proj * world_pos4;
    out.world_pos = world_pos4.xyz;
    out.world_normal = select(vec3<f32>(0.0, 1.0, 0.0), normalize(world_n_raw), dot(world_n_raw, world_n_raw) > 1e-8);
    out.world_tangent = select(vec3<f32>(1.0, 0.0, 0.0), normalize(world_t_raw), dot(world_t_raw, world_t_raw) > 1e-8);
    out.uv = in.uv;
    return out;
}

fn dir_to_equirect_uv(dir: vec3<f32>, rot_rad: f32) -> vec2<f32> {
    let phi = atan2(dir.x, dir.z) + rot_rad;
    let theta = acos(clamp(dir.y, -1.0, 1.0));
    let u = fract(phi / TAU + 0.5);
    let v = clamp(theta / PI, 0.002, 0.998);
    return vec2<f32>(u, v);
}

fn sample_hdri_lod(unit_dir: vec3<f32>, lod: f32) -> vec3<f32> {
    let uv = dir_to_equirect_uv(unit_dir, light_rig.hdri_params.x);
    let raw = textureSampleLevel(hdri_tex, hdri_sampler, uv, lod).rgb;
    let tier_scale = select(1.0, 4.0, light_rig.rig_counts.w == 2u);
    return raw * tier_scale * light_rig.hdri_params.y;
}

fn sample_irradiance(unit_dir: vec3<f32>) -> vec3<f32> {
    let uv = dir_to_equirect_uv(unit_dir, light_rig.hdri_params.x);
    let raw = textureSampleLevel(irrad_tex, hdri_sampler, uv, 0.0).rgb;
    let tier_scale = select(1.0, 4.0, light_rig.rig_counts.w == 2u);
    return raw * tier_scale * light_rig.hdri_params.y;
}

const VOGEL_PCF_16: array<vec2<f32>, 16> = array<vec2<f32>, 16>(
    vec2<f32>(0.1767767, 0.0000000),
    vec2<f32>(-0.2257722, 0.2068258),
    vec2<f32>(0.0345580, -0.3937712),
    vec2<f32>(0.2845713, 0.3711727),
    vec2<f32>(-0.5222232, -0.0923739),
    vec2<f32>(0.4946953, -0.3146848),
    vec2<f32>(-0.1654658, 0.6155250),
    vec2<f32>(-0.3155616, -0.6075943),
    vec2<f32>(0.6846422, 0.2500301),
    vec2<f32>(-0.7122560, 0.2940091),
    vec2<f32>(0.3433543, -0.7337287),
    vec2<f32>(0.2537305, 0.8089319),
    vec2<f32>(-0.7647461, -0.4431856),
    vec2<f32>(0.8971339, -0.1972327),
    vec2<f32>(-0.5475066, 0.7787725),
    vec2<f32>(-0.1264872, -0.9760896),
);

// 2-Phase PCSS-Lite on Tier 1 (8-tap textureLoad blocker search + dynamic 16-tap IGN Vogel PCF);
// Fixed 16-tap IGN Vogel PCF fallback on Tier 2 (512^2 GLES3).
fn sample_key_shadow(
    world_pos: vec3<f32>,
    face_n: vec3<f32>,
    key_dir: vec3<f32>,
    frag_xy: vec2<f32>,
    solo_idx: u32,
) -> f32 {
    let key_flags = light_rig.lights[0].flags_and_meta.y;
    let key_active = (key_flags & LIGHT_FLAG_ENABLED) != 0u
        && (key_flags & LIGHT_FLAG_MUTED) == 0u
        && (key_flags & LIGHT_FLAG_CASTS_SHADOW) != 0u
        && (solo_idx >= MAX_LIGHTS || solo_idx == 0u);
    if (!key_active) {
        return 1.0;
    }

    let ndotl_geo = max(dot(face_n, key_dir), 0.0);
    let sin_theta = sqrt(max(1.0 - ndotl_geo * ndotl_geo, 0.0));
    let normal_off = light_rig.shadow_params.y * (0.20 + 0.80 * sin_theta);
    let biased_pos = world_pos + face_n * normal_off;
    let shadow_clip = light_rig.key_light_view_proj * vec4<f32>(biased_pos, 1.0);
    let ndc = shadow_clip.xyz / max(shadow_clip.w, 1e-5);
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
    }
    let depth_bias = mix(0.0018, 0.0006, ndotl_geo);
    let depth_ref = clamp(ndc.z - depth_bias, 0.0, 1.0);
    let map_size_f = max(light_rig.shadow_params.x, 1.0);

    let ign = fract(52.9829189 * fract(dot(frag_xy, vec2<f32>(0.06711056, 0.00583715))));
    let rot = ign * TAU;
    let cos_rot = cos(rot);
    let sin_rot = sin(rot);

    var pcf_radius_texels = light_rig.shadow_params.z;
    var tap_depth_ref = depth_ref;

    if (light_rig.rig_counts.w == 1u) {
        let map_size_i = i32(map_size_f);
        let search_texels = clamp(light_rig.shadow_params.z * 7.5, 10.0, 32.0);
        let search_uv = search_texels / map_size_f;
        let slope_term = sin_theta / max(ndotl_geo, 0.25);
        let blocker_thresh = clamp(depth_ref - (0.0012 + slope_term * search_uv * 0.75), 0.0, 1.0);

        var blocker_sum = 0.0;
        var blocker_count = 0.0;
        for (var b: u32 = 0u; b < 8u; b = b + 1u) {
            let p = VOGEL_PCF_16[b * 2u + 1u];
            let rot_p = vec2<f32>(p.x * cos_rot - p.y * sin_rot, p.x * sin_rot + p.y * cos_rot);
            let tap_uv_b = clamp(uv + (rot_p * search_texels) / map_size_f, vec2<f32>(0.0), vec2<f32>(0.9999));
            let px_b = clamp(vec2<i32>(tap_uv_b * map_size_f), vec2<i32>(0), vec2<i32>(map_size_i - 1));
            let z_b = textureLoad(shadow_map, px_b, 0);
            if (z_b < blocker_thresh) {
                blocker_sum = blocker_sum + z_b;
                blocker_count = blocker_count + 1.0;
            }
        }

        if (blocker_count > 0.5) {
            let avg_blocker_z = blocker_sum / blocker_count;
            let dz = max(depth_ref - avg_blocker_z, 0.0);
            pcf_radius_texels = clamp((0.35 + dz * 58.0) * (light_rig.shadow_params.z * 0.65), 0.5, 32.0);
            tap_depth_ref = clamp(depth_ref - (pcf_radius_texels / map_size_f) * slope_term * 0.60, 0.0, 1.0);
        } else {
            pcf_radius_texels = min(light_rig.shadow_params.z, 1.15);
        }
    }

    let texel = pcf_radius_texels / map_size_f;
    let cr = cos_rot * texel;
    let sr = sin_rot * texel;

    var acc = 0.0;
    for (var i: u32 = 0u; i < 16u; i = i + 1u) {
        let p = VOGEL_PCF_16[i];
        let offset = vec2<f32>(p.x * cr - p.y * sr, p.x * sr + p.y * cr);
        let sample_uv = clamp(uv + offset, vec2<f32>(0.001), vec2<f32>(0.999));
        acc = acc + textureSampleCompareLevel(shadow_map, shadow_sampler, sample_uv, tap_depth_ref);
    }
    return acc * (1.0 / 16.0);
}

// Scene-independent cookie / Gobo texture projection using CPU 2x2 box-filter mipmap LOD.
fn sample_gobo(world_pos: vec3<f32>) -> f32 {
    if (light_rig.gobo_params.x < 0.5) {
        return 1.0;
    }
    let gobo_clip = light_rig.gobo_proj * vec4<f32>(world_pos, 1.0);
    let gobo_ndc = gobo_clip.xy / max(gobo_clip.w, 1e-5);
    let scale = max(light_rig.gobo_params.y, 0.05);
    let rot = light_rig.gobo_params.z;
    let c = cos(rot);
    let s = sin(rot);
    let p = vec2<f32>(gobo_ndc.x * c - gobo_ndc.y * s, gobo_ndc.x * s + gobo_ndc.y * c) / scale;
    let raw_uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    let mode_id = light_rig.gobo_params.x;
    let is_tiled = (mode_id > 1.5 && mode_id < 3.5);
    let uv = select(
        clamp(raw_uv, vec2<f32>(0.0), vec2<f32>(1.0)),
        fract(raw_uv),
        is_tiled,
    );
    let max_mip = f32(max(textureNumLevels(gobo_tex), 1u) - 1u);
    let lod = clamp(light_rig.gobo_params.w, 0.0, min(max_mip, 5.5));
    return textureSampleLevel(gobo_tex, gobo_matcap_sampler, uv, lod).r;
}

// Analytical soft-edge rectangular shadow blocker / gobo card between subject and key light.
fn sample_shadow_blocker(world_pos: vec3<f32>, key_dir: vec3<f32>) -> f32 {
    if (light_rig.blocker_params.x < 0.5) {
        return 1.0;
    }
    let b_az = light_rig.blocker_params.y;
    let b_el = light_rig.blocker_params.z;
    let b_size = max(light_rig.blocker_params.w, 0.05);
    let cos_el = cos(b_el);
    let b_dir = normalize(vec3<f32>(
        cos_el * sin(b_az),
        sin(b_el),
        cos_el * cos(b_az),
    ));
    let plane_center = b_dir * 1.15;
    let denom = dot(key_dir, b_dir);
    if (denom <= 0.05) {
        return 1.0;
    }
    let t = dot(plane_center - world_pos, b_dir) / denom;
    if (t <= 0.0) {
        return 1.0;
    }
    let hit = world_pos + key_dir * t;
    let up_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(b_dir.y) > 0.96);
    let right_ax = normalize(cross(up_ref, b_dir));
    let up_ax = normalize(cross(b_dir, right_ax));
    let rel = hit - plane_center;
    let half_ext = b_size * 0.5;
    let dx = abs(dot(rel, right_ax)) - half_ext;
    let dy = abs(dot(rel, up_ax)) - half_ext;
    let box_dist = length(max(vec2<f32>(dx, dy), vec2<f32>(0.0))) + min(max(dx, dy), 0.0);
    return smoothstep(-0.08, 0.08, box_dist);
}

fn distribution_ggx(ndoth: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = ndoth * ndoth * (a2 - 1.0) + 1.0;
    return a2 / max(PI * denom * denom, 1e-5);
}

fn geometry_smith(ndotv: f32, ndotl: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    let gv = ndotv / max(ndotv * (1.0 - k) + k, 1e-5);
    let gl = ndotl / max(ndotl * (1.0 - k) + k, 1e-5);
    return gv * gl;
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    let x = clamp(1.0 - cos_theta, 0.0, 1.0);
    let x2 = x * x;
    return f0 + (vec3<f32>(1.0) - f0) * (x2 * x2 * x);
}

fn fresnel_schlick_roughness(cos_theta: f32, f0: vec3<f32>, roughness: f32) -> vec3<f32> {
    let max_r = max(vec3<f32>(1.0 - roughness), f0);
    let x = clamp(1.0 - cos_theta, 0.0, 1.0);
    let x2 = x * x;
    return f0 + (max_r - f0) * (x2 * x2 * x);
}

fn env_brdf_approx(f0: vec3<f32>, roughness: f32, ndotv: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * ndotv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return max(f0 * ab.x + vec3<f32>(ab.y), vec3<f32>(0.0));
}

fn oren_nayar_diffuse(ndotl: f32, ndotv: f32, l: vec3<f32>, v: vec3<f32>, n: vec3<f32>, roughness: f32) -> f32 {
    let s2 = roughness * roughness;
    let a = 1.0 - 0.5 * (s2 / (s2 + 0.33));
    let b = 0.45 * (s2 / (s2 + 0.09));
    let l_perp = l - n * ndotl;
    let v_perp = v - n * ndotv;
    let cos_phi = dot(l_perp, v_perp) * inverseSqrt(max(dot(l_perp, l_perp) * dot(v_perp, v_perp), 1e-5));
    let sin_alpha = sqrt(max(0.0, 1.0 - min(ndotl, ndotv) * min(ndotl, ndotv)));
    let tan_beta = sqrt(max(0.0, 1.0 - max(ndotl, ndotv) * max(ndotl, ndotv))) / max(max(ndotl, ndotv), 0.05);
    return max(ndotl, 0.0) * (a + b * max(0.0, cos_phi) * sin_alpha * tan_beta) / PI;
}

@fragment
fn fs_main(in: VertexOutput) -> FragmentOut {
    let dpx = dpdx(in.world_pos);
    let dpy = dpdy(in.world_pos);
    let smooth_n = normalize(in.world_normal);
    let raw_face_n = cross(dpx, dpy);
    let face_len = length(raw_face_n);
    var face_n = select(smooth_n, raw_face_n / max(face_len, 1e-6), face_len > 1e-6);
    if (dot(face_n, smooth_n) < 0.0) {
        face_n = -face_n;
    }
    let is_planar = (material.material_flags.w & MATERIAL_FLAG_PLANAR_SHADING) != 0u;
    let is_ground = (material.material_flags.w & MATERIAL_FLAG_GROUND_PLANE) != 0u;
    let n = select(smooth_n, face_n, is_planar && !is_ground);
    let v = normalize(camera.camera_pos_fov.xyz - in.world_pos);
    let ndotv = max(dot(n, v), 0.001);

    let albedo = material.base_color_roughness.xyz;
    let roughness = clamp(material.base_color_roughness.w, 0.04, 1.0);
    let metallic = clamp(material.surface_params.x, 0.0, 1.0);
    let sss_weight = clamp(material.surface_params.y, 0.0, 1.0);
    let fresnel_rim_w = clamp(material.surface_params.w, 0.0, 1.0);
    let preset = material.material_flags.x;

    let active_count = min(light_rig.rig_counts.x, MAX_LIGHTS);
    let solo_idx = light_rig.rig_counts.y;
    let solo_active = solo_idx < MAX_LIGHTS;

    // Uniform-control-flow derivative for Terminator mask, plus gated Penner SSS LUT & shadow compare.
    let key_dir = normalize(light_rig.lights[0].position_or_dir.xyz);
    let ndotl_key_raw = dot(n, key_dir);
    let ndotl_fw = fwidth(ndotl_key_raw);
    var sss_lut_key = vec3<f32>(0.0);
    if (preset == MATERIAL_PRESET_SKIN_SSS) {
        let curvature = clamp(length(fwidth(n)) / max(length(fwidth(in.world_pos)), 0.001) * 0.35 * material.surface_params.z, 0.05, 0.98);
        sss_lut_key = textureSampleLevel(
            sss_lut_tex,
            linear_sampler,
            vec2<f32>(clamp(ndotl_key_raw * 0.5 + 0.5, 0.0, 1.0), curvature),
            0.0,
        ).rgb;
    }
    let shadow_map_key = sample_key_shadow(in.world_pos, face_n, key_dir, in.clip_pos.xy, solo_idx);
    let blocker_key = sample_shadow_blocker(in.world_pos, key_dir);
    let gobo_key = sample_gobo(in.world_pos);
    let raw_key_shadow = clamp(shadow_map_key * blocker_key * gobo_key, 0.0, 1.0);

    let ground_alpha = 1.0 - smoothstep(0.82, 1.55, length(in.world_pos.xz));
    let out_a = select(1.0, ground_alpha, is_ground);

    if (preset == MATERIAL_PRESET_MATCAP && !is_ground) {
        let view_n = normalize((camera.view * vec4<f32>(n, 0.0)).xyz);
        let mc_uv = clamp(
            vec2<f32>(view_n.x * 0.495 + 0.5, 0.5 - view_n.y * 0.495),
            vec2<f32>(0.002),
            vec2<f32>(0.998),
        );
        let matcap_col = textureSampleLevel(matcap_tex, gobo_matcap_sampler, mc_uv, 0.0).rgb * light_rig.hdri_params.w;
        var out: FragmentOut;
        out.hdr_color = vec4<f32>(max(matcap_col, vec3<f32>(0.0)) * out_a, out_a);
        out.shadow_masks = vec4<f32>(0.0, 0.0, 0.0, out_a);
        return out;
    }

    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    var lo = vec3<f32>(0.0);
    let t_raw = in.world_tangent - n * dot(n, in.world_tangent);
    let t_fallback = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n.x) > 0.9);
    let t_dir = normalize(select(cross(n, t_fallback), t_raw, dot(t_raw, t_raw) > 1e-5));
    let hair_strand_dir = normalize(cross(n, t_dir));

    for (var i: u32 = 0u; i < active_count; i = i + 1u) {
        let light = light_rig.lights[i];
        let kind = light.flags_and_meta.x;
        let flags = light.flags_and_meta.y;
        let is_enabled = (flags & LIGHT_FLAG_ENABLED) != 0u;
        let is_muted = (flags & LIGHT_FLAG_MUTED) != 0u;
        if (!is_enabled || is_muted || (solo_active && i != solo_idx)) {
            continue;
        }

        var l_dir_diff = normalize(light.position_or_dir.xyz);
        var l_dir_spec = l_dir_diff;
        var atten = 1.0;
        var spec_roughness = roughness;

        if (kind == LIGHT_KIND_POINT) {
            let to_light = light.position_or_dir.xyz - in.world_pos;
            let dist = max(length(to_light), 0.05);
            l_dir_diff = to_light / dist;
            l_dir_spec = l_dir_diff;
            atten = 1.0 / (1.0 + 0.25 * dist * dist);
        } else if (kind == LIGHT_KIND_AREA) {
            // Diffuse uses area center (camera-invariant); Specular uses Karis representative-point softbox.
            let center = light.position_or_dir.xyz;
            let to_center = center - in.world_pos;
            let center_dist = max(length(to_center), 0.1);
            l_dir_diff = to_center / center_dist;
            atten = 1.0 / (1.0 + 0.12 * center_dist * center_dist);

            let right_axis = normalize(light.area_tangent_height.xyz);
            let fwd_axis = normalize(-center);
            let up_axis = normalize(cross(right_axis, fwd_axis));
            let r_vec = reflect(-v, n);
            let half_w = light.position_or_dir.w * 0.5;
            let half_h = light.area_tangent_height.w * 0.5;
            let t_plane = dot(to_center, fwd_axis) / min(dot(r_vec, fwd_axis), -0.05);
            let hit_p = in.world_pos + r_vec * max(t_plane, 0.0);
            let delta_p = hit_p - center;
            let clamped = right_axis * clamp(dot(delta_p, right_axis), -half_w, half_w)
                        + up_axis * clamp(dot(delta_p, up_axis), -half_h, half_h);
            let rep_pos = center + clamped;
            let to_rep = rep_pos - in.world_pos;
            let rep_dist = max(length(to_rep), 0.1);
            l_dir_spec = to_rep / rep_dist;
            spec_roughness = clamp(roughness + max(half_w, half_h) / max(2.0 * center_dist, 0.2), 0.04, 1.0);
        }

        let ndotl_raw = dot(n, l_dir_diff);
        let ndotl_diff = max(ndotl_raw, 0.0);
        let ndotl_spec = max(dot(n, l_dir_spec), 0.0);
        if (ndotl_diff <= 0.0 && ndotl_spec <= 0.0 && preset != MATERIAL_PRESET_SKIN_SSS && preset != MATERIAL_PRESET_TOON) {
            continue;
        }
        let hv = v + l_dir_spec;
        let h = select(n, normalize(hv), dot(hv, hv) > 1e-6);
        let ndoth = max(dot(n, h), 0.0);
        let hdotv = max(dot(h, v), 0.0);

        let shadow = select(1.0, raw_key_shadow, i == 0u);
        let key_tint = mix(vec3<f32>(1.0), light_rig.canvas_key_tint.xyz, select(0.0, light_rig.canvas_key_tint.w, i == 0u));
        let radiance = light.color_intensity.xyz * light.color_intensity.w * atten * key_tint;

        let f = fresnel_schlick(hdotv, f0);
        let d = distribution_ggx(ndoth, spec_roughness);
        let g = geometry_smith(ndotv, ndotl_spec, spec_roughness);
        var spec = (d * g * f) / max(4.0 * ndotv * ndotl_spec, 1e-4);

        var diffuse_term = vec3<f32>(ndotl_diff / PI);
        var spec_scale = 1.0;
        var extra_spec = vec3<f32>(0.0);
        var shadow_weight = mix(1.0, shadow, light_rig.shadow_params.w);

        if (preset == MATERIAL_PRESET_MATTE_CLAY) {
            diffuse_term = vec3<f32>(oren_nayar_diffuse(ndotl_diff, ndotv, l_dir_diff, v, n, roughness));
            spec_scale = 0.35;
        } else if (preset == MATERIAL_PRESET_SKIN_SSS) {
            let sss_sample = select(
                vec3<f32>(clamp(ndotl_raw * 0.45 + 0.35, 0.0, 1.0)),
                sss_lut_key,
                i == 0u
            );
            let lambert = vec3<f32>(ndotl_diff / PI);
            let sss_diffuse = (sss_sample * material.sss_scatter_color.xyz * 0.45 + sss_sample * 0.55) / PI;
            diffuse_term = mix(lambert, sss_diffuse, sss_weight);
            spec_scale = 0.55;
        } else if (preset == MATERIAL_PRESET_TOON) {
            let steps = clamp(round(material.params0.x), 2.0, 6.0);
            let hardness = clamp(material.params0.y, 0.0, 1.0);
            let toon_aa = clamp(ndotl_fw * 1.2 + mix(0.14, 0.012, hardness), 0.008, 0.22);
            let lit_shift = ndotl_raw - 0.015;
            let term_step = smoothstep(-toon_aa, toon_aa, lit_shift);
            let shadow_gate = smoothstep(0.35 - 0.12 * (1.0 - hardness), 0.65 + 0.12 * (1.0 - hardness), shadow_weight);
            let lit_gate = term_step * shadow_gate;
            var upper_bands = 0.0;
            for (var s_idx: u32 = 1u; s_idx < 6u; s_idx = s_idx + 1u) {
                if (f32(s_idx) < steps - 0.5) {
                    let thr = f32(s_idx) / (steps - 1.0);
                    upper_bands = upper_bands + smoothstep(thr - toon_aa, thr + toon_aa, max(lit_shift, 0.0));
                }
            }
            let band_val = mix(0.08, 0.38 + 0.62 * (upper_bands / max(steps - 1.0, 1.0)), lit_gate);
            diffuse_term = vec3<f32>(band_val / PI);
            spec_scale = 0.0;
            let spec_cut = smoothstep(0.86 - toon_aa, 0.86 + toon_aa, ndoth) * lit_gate;
            extra_spec = vec3<f32>(spec_cut * 0.25 * (1.0 - roughness));
            shadow_weight = 1.0;
        } else if (preset == MATERIAL_PRESET_HAIR) {
            let aniso = clamp(material.params0.x, 0.0, 1.0);
            let t1 = normalize(hair_strand_dir + n * material.params0.y);
            let t2 = normalize(hair_strand_dir + n * material.params0.z);
            let sin_th1 = sqrt(max(1.0 - dot(t1, h) * dot(t1, h), 0.0));
            let sin_th2 = sqrt(max(1.0 - dot(t2, h) * dot(t2, h), 0.0));
            let lobe1 = pow(sin_th1, mix(24.0, 110.0, aniso)) * (0.28 + 0.48 * aniso);
            let lobe2 = pow(sin_th2, mix(10.0, 42.0, aniso)) * (0.14 + 0.22 * aniso);
            diffuse_term = vec3<f32>(clamp((ndotl_raw + 0.15) / 1.15, 0.0, 1.0) / PI);
            spec_scale = 0.35;
            extra_spec = (vec3<f32>(lobe1) + albedo * lobe2) * ndotl_diff;
        } else if (preset == MATERIAL_PRESET_CLOTH) {
            let sheen = clamp(material.params0.x, 0.0, 1.0);
            diffuse_term = vec3<f32>(oren_nayar_diffuse(ndotl_diff, ndotv, l_dir_diff, v, n, max(roughness, 0.55)));
            spec_scale = 0.18;
            let graze = pow(max(1.0 - ndotv, 0.0), 3.0);
            let back_scatter = pow(max(1.0 - ndoth, 0.0), 2.5);
            extra_spec = mix(albedo, vec3<f32>(1.0), 0.45) * (graze * 0.45 + back_scatter * 0.15) * sheen * (0.25 + 0.75 * ndotl_diff);
        } else if (preset == MATERIAL_PRESET_CERAMIC) {
            let clearcoat = clamp(material.params0.x, 0.0, 1.0);
            let coat_rough = clamp(material.params0.y, 0.04, 0.35);
            let d_coat = distribution_ggx(ndoth, coat_rough);
            let g_coat = geometry_smith(ndotv, ndotl_spec, coat_rough);
            let f_coat = fresnel_schlick(hdotv, vec3<f32>(0.04));
            extra_spec = ((d_coat * g_coat * f_coat) / max(4.0 * ndotv * ndotl_spec, 1e-4)) * ndotl_spec * clearcoat;
        }

        let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
        let direct_contrib = (kd * albedo * diffuse_term + spec * ndotl_spec * spec_scale + extra_spec) * radiance * shadow_weight;

        // Soft subsurface wrap + subtle chromatic terminator warm scatter on Skin SSS Key light.
        var wrap_sss = vec3<f32>(0.0);
        if (preset == MATERIAL_PRESET_SKIN_SSS && i == 0u) {
            let term_chroma_band = exp(-pow((ndotl_raw - 0.02) / 0.075, 2.0)) * (0.35 + 0.65 * shadow);
            wrap_sss = albedo * material.sss_scatter_color.xyz * (sss_lut_key * 0.14 + term_chroma_band * 0.042) * sss_weight * radiance;
        }
        lo = lo + direct_contrib + wrap_sss;
    }

    // HDRI IBL: pre-convolved SH diffuse irradiance + mip-prefiltered GGX specular with EnvBRDF.
    let f_env = fresnel_schlick_roughness(ndotv, f0, roughness);
    let kd_env = (vec3<f32>(1.0) - f_env) * (1.0 - metallic);
    var irrad = vec3<f32>(0.0);
    var env_diffuse = vec3<f32>(0.0);
    var env_spec = vec3<f32>(0.0);
    if (light_rig.hdri_params.y > 0.0) {
        irrad = sample_irradiance(n);
        let max_mip = f32(max(textureNumLevels(hdri_tex), 1u) - 1u);
        let refl_dir = normalize(reflect(-v, n));
        let refl = sample_hdri_lod(refl_dir, roughness * max_mip);
        let env_brdf = env_brdf_approx(f0, roughness, ndotv);
        let shadow_tint = mix(vec3<f32>(1.0), light_rig.canvas_shadow_tint.xyz + vec3<f32>(0.25), light_rig.canvas_shadow_tint.w);
        env_diffuse = kd_env * albedo * irrad * shadow_tint;
        let env_spec_scale = select(1.0, 0.35, preset == MATERIAL_PRESET_MATTE_CLAY || preset == MATERIAL_PRESET_TOON || preset == MATERIAL_PRESET_CLOTH);
        env_spec = refl * env_brdf * env_spec_scale;
        if (preset == MATERIAL_PRESET_CERAMIC && !is_ground) {
            let coat_rough = clamp(material.params0.y, 0.04, 0.35);
            let coat_refl = sample_hdri_lod(refl_dir, coat_rough * max_mip);
            let coat_brdf = env_brdf_approx(vec3<f32>(0.04), coat_rough, ndotv);
            env_spec = env_spec + coat_refl * coat_brdf * clamp(material.params0.x, 0.0, 1.0);
        }
    }
    let ambient_floor = albedo * light_rig.hdri_params.z;

    // Optional Schlick rim Fresnel highlight
    var fresnel_rim = vec3<f32>(0.0);
    if (fresnel_rim_w > 0.0) {
        let rim_pow = max(material.sss_scatter_color.w, 1.5);
        let rim_factor = pow(max(1.0 - ndotv, 1e-4), rim_pow) * fresnel_rim_w * select(0.35, 1.25, preset == MATERIAL_PRESET_FRESNEL);
        fresnel_rim = irrad * rim_factor;
    }

    // Sky/Ground Hemisphere Bounce Light (zero light-slot cost)
    var hemi_bounce = vec3<f32>(0.0);
    if (light_rig.hemi_ground_enabled.w > 0.5) {
        let hemi_t = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
        let hemi_col = mix(light_rig.hemi_ground_enabled.xyz, light_rig.hemi_sky_intensity.xyz, hemi_t);
        hemi_bounce = kd_env * albedo * hemi_col * light_rig.hemi_sky_intensity.w;
    }

    var final_hdr = (lo + env_diffuse + env_spec + ambient_floor + fresnel_rim + hemi_bounce) * light_rig.hdri_params.w;

    if (!is_ground
        && (slot_xform.slot_flags.x & SLOT_FLAG_SELECTED) != 0u
        && (slot_xform.slot_flags.x & SLOT_FLAG_MULTI_ACTIVE) != 0u) {
        let sel_rim = pow(max(1.0 - ndotv, 0.0), 4.0) * 0.16 * light_rig.hdri_params.w;
        final_hdr = final_hdr + vec3<f32>(0.055, 0.185, 0.265) * sel_rim;
    }

    // Split-normal-safe Terminator mask: clamped fwidth + strict narrow N·L window so lit faces never wireframe.
    let ndotl_fw_clamped = clamp(ndotl_fw, 0.004, 0.045);
    let band_width = clamp(ndotl_fw_clamped * 1.4, 0.032, 0.065);
    let term_dist = abs(ndotl_key_raw - 0.015);
    let term_band = 1.0 - smoothstep(0.0, band_width, term_dist);
    let lit_face_gate = 1.0 - smoothstep(0.08, 0.14, term_dist);
    let term_mask = select(
        clamp(term_band * lit_face_gate * (0.45 + 0.55 * raw_key_shadow), 0.0, 1.0),
        0.0,
        is_ground
    );
    let form_shadow_mask = select(1.0 - smoothstep(-0.04, 0.05, ndotl_key_raw), 0.0, is_ground);
    let cast_shadow_mask = clamp((1.0 - raw_key_shadow) * smoothstep(-0.02, 0.08, ndotl_key_raw), 0.0, 1.0);

    var out: FragmentOut;
    out.hdr_color = vec4<f32>(max(final_hdr, vec3<f32>(0.0)) * out_a, out_a);
    out.shadow_masks = vec4<f32>(term_mask * out_a, form_shadow_mask * out_a, cast_shadow_mask * out_a, out_a);
    return out;
}
