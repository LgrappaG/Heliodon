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

// --- Diegetic 3D Light Gizmo Overlay Pass (ZERO dashed lines, ZERO rings, ZERO text) ---

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(0) @binding(1) var<uniform> gizmo_u: GizmoUniforms;
@group(0) @binding(2) var<uniform> guide_u: GuideUniforms;

struct GizmoVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) aim_2d: vec2<f32>,
    @location(2) @interpolate(flat) light_idx: u32,
};

@vertex
fn vs_gizmo(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) iid: u32,
) -> GizmoVsOut {
    var out: GizmoVsOut;
    if (iid >= gizmo_u.gizmo_meta.x || iid >= MAX_LIGHTS) {
        out.clip_pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        out.local_uv = vec2<f32>(0.0);
        out.aim_2d = vec2<f32>(1.0, 0.0);
        out.light_idx = 0u;
        return out;
    }

    let g = gizmo_u.gizmos[iid];
    if (g.color_alpha.w <= 0.002) {
        out.clip_pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        out.local_uv = vec2<f32>(0.0);
        out.aim_2d = vec2<f32>(1.0, 0.0);
        out.light_idx = iid;
        return out;
    }

    // 2 triangles covering [-1, 1]^2 billboard around the 3D light position.
    var quad = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0)
    );
    let corner = quad[vid % 6u];

    // Camera-right and camera-up in world space from view matrix rows 0 & 1.
    let cam_right = normalize(vec3<f32>(camera.view[0].x, camera.view[1].x, camera.view[2].x));
    let cam_up = normalize(vec3<f32>(camera.view[0].y, camera.view[1].y, camera.view[2].y));

    // Scale quad slightly larger (2.2x) to give room for aim-tick + intensity radial arc gauge.
    let span = g.world_pos_radius.w * 2.2;
    let world_p = g.world_pos_radius.xyz + (cam_right * corner.x + cam_up * corner.y) * span;

    let aim_3d = g.aim_dir_intensity.xyz;
    let aim_x = dot(aim_3d, cam_right);
    let aim_y = dot(aim_3d, cam_up);
    let aim_len = length(vec2<f32>(aim_x, aim_y));
    let aim_2d = select(vec2<f32>(0.0, -1.0), vec2<f32>(aim_x, aim_y) / aim_len, aim_len > 1e-4);

    out.clip_pos = camera.view_proj * vec4<f32>(world_p, 1.0);
    out.local_uv = corner * 2.2;
    out.aim_2d = aim_2d;
    out.light_idx = iid;
    return out;
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn sd_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-5), 0.0, 1.0);
    return length(pa - ba * h);
}

@fragment
fn fs_gizmo(in: GizmoVsOut) -> @location(0) vec4<f32> {
    if (in.light_idx >= gizmo_u.gizmo_meta.x || in.light_idx >= MAX_LIGHTS) {
        discard;
    }
    let g = gizmo_u.gizmos[in.light_idx];
    let base_alpha = g.color_alpha.w;
    if (base_alpha <= 0.002) {
        discard;
    }

    let p = in.local_uv;
    let r = length(p);
    let kind = g.kind_state.x;
    let flags = g.kind_state.y;
    let is_occluded = gizmo_u.gizmo_meta.y == 1u;
    let is_hovered = (flags & GIZMO_STATE_HOVERED) != 0u;
    let is_dragging = (flags & GIZMO_STATE_DRAGGING) != 0u;
    let is_selected = (flags & GIZMO_STATE_SELECTED) != 0u;
    let show_gauge = (flags & GIZMO_STATE_SHOW_GAUGE) != 0u;

    let aa = max(fwidth(r), 0.035);
    var shape_a = 0.0;

    if (is_occluded) {
        // Pure soft translucent solid orb behind subject (zero surrounding rings or lines).
        shape_a = (1.0 - smoothstep(0.50 - aa, 0.50 + aa, r)) * 0.48;
    } else {
        if (kind == LIGHT_KIND_AREA) {
            // Clean oriented softbox rectangle without outer border lines.
            let right_2d = vec2<f32>(-in.aim_2d.y, in.aim_2d.x);
            let q = vec2<f32>(dot(p, right_2d), dot(p, in.aim_2d));
            let box_d = sd_rounded_box(q, vec2<f32>(0.64, 0.40), 0.14);
            shape_a = 1.0 - smoothstep(0.0, aa, box_d);
        } else {
            // Pure solid light orb (zero orbit rings, zero spoke lines, zero outer halo rings).
            let orb_r = select(0.54, 0.62, is_hovered || is_selected || is_dragging);
            shape_a = 1.0 - smoothstep(orb_r - aa, orb_r + aa, r);
        }
    }

    let total_a = clamp(shape_a * base_alpha, 0.0, 1.0);
    if (total_a <= 0.002) {
        discard;
    }
    let highlight = select(0.0, 0.18, !is_occluded && (is_hovered || is_dragging));
    let col = mix(g.color_alpha.xyz, vec3<f32>(1.0), highlight);
    return vec4<f32>(col * total_a, total_a);
}

// --- 2-Pass Continuous 3D Loomis & Perspective Grid Ribbon Pass ---

struct GuideVertexInput {
    @location(0) pos_a: vec3<f32>,
    @location(1) pos_b: vec3<f32>,
    @location(2) params: vec4<f32>,
    @location(3) color_meta: vec4<f32>,
};

struct GuideVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) edge_px: f32,
    @location(1) half_w_px: f32,
    @location(2) alpha_base: f32,
    @location(3) back_ratio: f32,
    @location(4) color_lin: vec3<f32>,
};

@vertex
fn vs_guide(in: GuideVertexInput) -> GuideVsOut {
    var out: GuideVsOut;
    let end_t = in.params.x;
    let side = in.params.y;
    let dpr = max(camera.model_turntable.w, 1.0);
    let half_w_px = max(in.params.z, 0.35) * dpr;
    let aa_pad_px = 0.75 * dpr;

    out.edge_px = side * (half_w_px + aa_pad_px);
    out.half_w_px = half_w_px;
    out.alpha_base = in.params.w;
    out.back_ratio = in.color_meta.w;
    out.color_lin = in.color_meta.xyz;

    var clip0 = camera.view_proj * vec4<f32>(in.pos_a, 1.0);
    var clip1 = camera.view_proj * vec4<f32>(in.pos_b, 1.0);
    let near_w = 1e-3;
    if (clip0.w <= near_w && clip1.w <= near_w) {
        out.clip_pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return out;
    }
    if (clip0.w < near_w) {
        let t_clip = clamp((near_w - clip0.w) / (clip1.w - clip0.w), 0.0, 1.0);
        clip0 = mix(clip0, clip1, t_clip);
    } else if (clip1.w < near_w) {
        let t_clip = clamp((near_w - clip1.w) / (clip0.w - clip1.w), 0.0, 1.0);
        clip1 = mix(clip1, clip0, t_clip);
    }

    let vp = max(camera.viewport_params.xy, vec2<f32>(1.0, 1.0));
    let ndc0 = clip0.xy / clip0.w;
    let ndc1 = clip1.xy / clip1.w;
    let delta_px = (ndc1 - ndc0) * vp * 0.5;
    let len_px = length(delta_px);
    let tang = select(vec2<f32>(1.0, 0.0), delta_px / max(len_px, 1e-4), len_px > 1e-4);
    let perp = vec2<f32>(-tang.y, tang.x);

    var clip_end = select(clip0, clip1, end_t > 0.5);
    let end_sign = select(-1.0, 1.0, end_t > 0.5);
    let offset_px = perp * (side * (half_w_px + aa_pad_px)) + tang * (end_sign * 0.35 * dpr);
    let offset_ndc = offset_px * (2.0 / vp);
    clip_end.x = clip_end.x + offset_ndc.x * clip_end.w;
    clip_end.y = clip_end.y + offset_ndc.y * clip_end.w;
    clip_end.z = clip_end.z - guide_u.guide_params.z * clip_end.w;
    out.clip_pos = clip_end;
    return out;
}

@fragment
fn fs_guide(in: GuideVsOut) -> @location(0) vec4<f32> {
    let dist_px = abs(in.edge_px);
    let dpr = max(camera.model_turntable.w, 1.0);
    let aa = 1.0 - smoothstep(max(in.half_w_px - 0.5 * dpr, 0.0), in.half_w_px + 0.75 * dpr, dist_px);
    let pass_scale = select(
        guide_u.guide_params.x,
        guide_u.guide_params.y * in.back_ratio,
        guide_u.guide_meta.x == GUIDE_PASS_BACK
    );
    let total_a = clamp(in.alpha_base * pass_scale * aa, 0.0, 1.0);
    if (total_a <= 0.002) {
        discard;
    }
    return vec4<f32>(in.color_lin * total_a, total_a);
}
