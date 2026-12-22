// Heliodon (ProjectY) — Locked GPU Uniform Contracts (WGSL)
// Rule: 100% std140 / WebGPU 16-byte aligned. ZERO `vec3<f32>` inside uniform structs.
// Every struct here MUST mirror `contracts/gpu_uniforms.rs` byte-for-byte.

const MAX_LIGHTS: u32 = 4u;
const MAX_JOINTS: u32 = 64u;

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

// Total size: 80 bytes (5 * 16)
struct PostProcessUniforms {
    backdrop_color_alpha: vec4<f32>,    // offset 0  (16B): xyz=linear_backdrop_rgb, w=transparent_export_flag(0/1)
    value_notan_params: vec4<f32>,      // offset 16 (16B): x=notan_threshold_bias, y=terminator_width_px, z=terminator_opacity, w=squint_amount
    terminator_color_squint: vec4<f32>, // offset 32 (16B): xyz=linear_terminator_rgb, w=squint_contrast_boost
    modes_packed: vec4<u32>,            // offset 48 (16B): x=tonemap_mode, y=value_mode, z=overlay_flags, w=output_needs_srgb_encode
    resolution_info: vec4<f32>,         // offset 64 (16B): x=w_px, y=h_px, z=1/w_px, w=1/h_px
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

// --- Stage 3: Tonemap, Value/Notan, 13-Tap Squint, Terminator, Flip H, Diegetic Gizmos & sRGB Resolve ---

@group(0) @binding(0) var<uniform> post: PostProcessUniforms;
@group(0) @binding(1) var hdr_tex: texture_2d<f32>;
@group(0) @binding(2) var terminator_tex: texture_2d<f32>;
@group(0) @binding(3) var linear_sampler: sampler;
@group(0) @binding(4) var gizmo_tex: texture_2d<f32>;

struct FsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> FsOut {
    let x = f32(i32(vid & 1u) * 4 - 1);
    let y = f32(i32((vid >> 1u) & 1u) * 4 - 1);
    var out: FsOut;
    out.clip_pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn srgb_to_linear_scalar(c: f32) -> f32 {
    let x = clamp(c, 0.0, 1.0);
    if (x <= 0.04045) {
        return x / 12.92;
    }
    return pow((x + 0.055) / 1.055, 2.4);
}

fn linear_to_srgb_scalar(c: f32) -> f32 {
    let x = clamp(c, 0.0, 1.0);
    if (x <= 0.0031308) {
        return x * 12.92;
    }
    return 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}

fn linear_to_srgb3(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        linear_to_srgb_scalar(rgb.r),
        linear_to_srgb_scalar(rgb.g),
        linear_to_srgb_scalar(rgb.b)
    );
}

// Khronos PBR Neutral Tonemapper
fn tonemap_neutral(color: vec3<f32>) -> vec3<f32> {
    let start_compression = 0.8 - 0.04;
    let desaturation = 0.15;
    let x = min(color.r, min(color.g, color.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    var c = color - vec3<f32>(offset);
    let peak = max(c.r, max(c.g, c.b));
    if (peak < start_compression) {
        return max(c, vec3<f32>(0.0));
    }
    let d = 1.0 - start_compression;
    let new_peak = 1.0 - d * d / (peak + d - start_compression);
    c = c * (new_peak / peak);
    let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
    return max(mix(c, vec3<f32>(new_peak), g), vec3<f32>(0.0));
}

// AgX approximation (Troy Sobotka / Blender AgX)
fn agx_default_contrast(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2
        - 40.14 * x4 * x
        + 31.96 * x4
        - 6.868 * x2 * x
        + 0.4298 * x2
        + 0.1191 * x
        - 0.00232;
}

fn tonemap_agx(color: vec3<f32>) -> vec3<f32> {
    let agx_mat = mat3x3<f32>(
        vec3<f32>(0.84247906, 0.04232824, 0.04237565),
        vec3<f32>(0.0784336,  0.87846864, 0.0784336),
        vec3<f32>(0.07922375, 0.07916613, 0.87914297)
    );
    let agx_mat_inv = mat3x3<f32>(
        vec3<f32>(1.196879, -0.05289685, -0.05297163),
        vec3<f32>(-0.09802088, 1.1519031, -0.09804345),
        vec3<f32>(-0.09902975, -0.09896118, 1.1510737)
    );
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    var val = agx_mat * max(color, vec3<f32>(1e-6));
    val = clamp(log2(val), vec3<f32>(min_ev), vec3<f32>(max_ev));
    val = (val - min_ev) / (max_ev - min_ev);
    val = agx_default_contrast(val);
    val = agx_mat_inv * val;
    val = clamp(val, vec3<f32>(0.0), vec3<f32>(1.0));
    return pow(val, vec3<f32>(2.2));
}

fn linear_srgb_to_oklab_l(rgb: vec3<f32>) -> f32 {
    let l = 0.41222146 * rgb.r + 0.53633255 * rgb.g + 0.051445995 * rgb.b;
    let m = 0.2119035 * rgb.r + 0.6806995 * rgb.g + 0.10739696 * rgb.b;
    let s = 0.08830246 * rgb.r + 0.28171885 * rgb.g + 0.6299787 * rgb.b;
    let l_ = pow(max(l, 0.0), 1.0 / 3.0);
    let m_ = pow(max(m, 0.0), 1.0 / 3.0);
    let s_ = pow(max(s, 0.0), 1.0 / 3.0);
    return clamp(0.21045426 * l_ + 0.7936178 * m_ - 0.004072047 * s_, 0.0, 1.0);
}

const VOGEL_SQUINT_13: array<vec3<f32>, 13> = array<vec3<f32>, 13>(
    vec3<f32>(0.1961161, 0.0000000, 0.9188656),
    vec3<f32>(-0.2504717, 0.2294527, 0.7758111),
    vec3<f32>(0.0383387, -0.4368499, 0.6550282),
    vec3<f32>(0.3157035, 0.4117792, 0.5530495),
    vec3<f32>(-0.5793546, -0.1024796, 0.4669475),
    vec3<f32>(0.5488152, -0.3491114, 0.3942503),
    vec3<f32>(-0.1835678, 0.6828637, 0.3328711),
    vec3<f32>(-0.3500842, -0.6740654, 0.2810477),
    vec3<f32>(0.7595423, 0.2773834, 0.2372925),
    vec3<f32>(-0.7901771, 0.3261739, 0.2003494),
    vec3<f32>(0.3809174, -0.8139989, 0.1691578),
    vec3<f32>(0.2814887, 0.8974294, 0.1428223),
    vec3<f32>(-0.8484096, -0.4916703, 0.1205869),
);

@fragment
fn fs_resolve(in: FsOut) -> @location(0) vec4<f32> {
    let overlay_flags = post.modes_packed.z;
    let flip_h = (overlay_flags & POST_OVERLAY_FLIP_H) != 0u;
    let sample_uv = select(in.uv, vec2<f32>(1.0 - in.uv.x, in.uv.y), flip_h);

    let base_hdr = textureSampleLevel(hdr_tex, linear_sampler, sample_uv, 0.0);
    var mrt_masks = vec4<f32>(0.0);
    if ((overlay_flags & (POST_OVERLAY_TERMINATOR | POST_OVERLAY_FORM_VS_CAST_SHADOW)) != 0u) {
        mrt_masks = textureSampleLevel(terminator_tex, linear_sampler, sample_uv, 0.0);
    }
    let term_mask = mrt_masks.r;
    var gizmo_sample = vec4<f32>(0.0);
    if ((overlay_flags & POST_OVERLAY_GIZMOS_ACTIVE) != 0u) {
        gizmo_sample = textureSampleLevel(gizmo_tex, linear_sampler, sample_uv, 0.0);
    }

    // Single-pass 13-tap IGN-rotated Gaussian-weighted optical Squint blur (premultiplied HDR).
    let squint_amt = clamp(post.value_notan_params.w, 0.0, 1.0);
    var alpha = clamp(base_hdr.a, 0.0, 1.0);
    var mesh_hdr = select(vec3<f32>(0.0), base_hdr.rgb / max(alpha, 1e-4), alpha > 0.001);
    if (squint_amt > 0.001) {
        let min_dim = min(post.resolution_info.x, post.resolution_info.y);
        let px_radius = min_dim * 0.038 * squint_amt;
        let uv_scale = px_radius * post.resolution_info.zw;
        let ign = fract(52.9829189 * fract(dot(in.clip_pos.xy, vec2<f32>(0.06711056, 0.00583715))));
        let rot = ign * 6.2831853;
        let cr = cos(rot);
        let sr = sin(rot);
        var acc_rgb = vec3<f32>(0.0);
        var acc_a = 0.0;
        var acc_w = 0.0;
        for (var k: u32 = 0u; k < 13u; k = k + 1u) {
            let v = VOGEL_SQUINT_13[k];
            let rot_dir = vec2<f32>(v.x * cr - v.y * sr, v.x * sr + v.y * cr);
            let tap_uv = clamp(sample_uv + rot_dir * uv_scale, vec2<f32>(0.001), vec2<f32>(0.999));
            let tap = textureSampleLevel(hdr_tex, linear_sampler, tap_uv, 0.0);
            let tap_a = clamp(tap.a, 0.0, 1.0);
            acc_rgb = acc_rgb + tap.rgb * v.z;
            acc_a = acc_a + tap_a * v.z;
            acc_w = acc_w + v.z;
        }
        alpha = clamp(acc_a / max(acc_w, 1e-4), 0.0, 1.0);
        mesh_hdr = acc_rgb / max(acc_a, 1e-4);
        // Gentle squint contrast push on mesh values to merge mid-tones.
        if (alpha > 0.001) {
            mesh_hdr = max(pow(max(mesh_hdr, vec3<f32>(1e-5)), vec3<f32>(post.terminator_color_squint.w)), vec3<f32>(0.0));
        }
    }

    let is_transparent_export = post.backdrop_color_alpha.w > 0.5;

    // Tonemap ONLY foreground pixels and ONLY the active tonemapper (uniform control flow).
    var mesh_tonemapped = vec3<f32>(0.0);
    if (alpha > 0.001) {
        if (post.modes_packed.x == TONEMAP_AGX) {
            mesh_tonemapped = tonemap_agx(mesh_hdr);
        } else {
            mesh_tonemapped = tonemap_neutral(mesh_hdr);
        }
    }
    var col = select(
        mix(post.backdrop_color_alpha.xyz, mesh_tonemapped, alpha),
        mesh_tonemapped,
        is_transparent_export
    );

    // Value / Notan Suite (uniform-control-flow derivatives for smooth anti-aliased Notan bands).
    let value_mode = post.modes_packed.y;
    if (value_mode == VALUE_MODE_REC709) {
        let y = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
        col = vec3<f32>(y);
    } else if (value_mode == VALUE_MODE_OKLAB_L) {
        let l_comp = linear_srgb_to_oklab_l(col);
        col = vec3<f32>(srgb_to_linear_scalar(l_comp));
    } else if (value_mode == VALUE_MODE_NOTAN_2T || value_mode == VALUE_MODE_NOTAN_3T || value_mode == VALUE_MODE_NOTAN_5T) {
        let bias = post.value_notan_params.x;
        let l_star = clamp(linear_srgb_to_oklab_l(mesh_tonemapped) + bias, 0.0, 1.0);
        let aa_notan = clamp(fwidth(l_star) * 0.75, 0.002, 0.025);
        var q_srgb = l_star;
        if (value_mode == VALUE_MODE_NOTAN_2T) {
            let t1 = smoothstep(0.50 - aa_notan, 0.50 + aa_notan, l_star);
            q_srgb = mix(0.14, 0.88, t1);
        } else if (value_mode == VALUE_MODE_NOTAN_3T) {
            let t1 = smoothstep(0.36 - aa_notan, 0.36 + aa_notan, l_star);
            let t2 = smoothstep(0.68 - aa_notan, 0.68 + aa_notan, l_star);
            q_srgb = mix(0.14, mix(0.50, 0.88, t2), t1);
        } else {
            let t1 = smoothstep(0.22 - aa_notan, 0.22 + aa_notan, l_star);
            let t2 = smoothstep(0.40 - aa_notan, 0.40 + aa_notan, l_star);
            let t3 = smoothstep(0.58 - aa_notan, 0.58 + aa_notan, l_star);
            let t4 = smoothstep(0.76 - aa_notan, 0.76 + aa_notan, l_star);
            q_srgb = mix(0.10, mix(0.30, mix(0.50, mix(0.72, 0.90, t4), t3), t2), t1);
        }
        let notan_lin = vec3<f32>(srgb_to_linear_scalar(q_srgb));
        col = select(mix(post.backdrop_color_alpha.xyz, notan_lin, alpha), notan_lin, is_transparent_export);
    } else if (value_mode == VALUE_MODE_SILHOUETTE) {
        let is_cal_gray = (overlay_flags & POST_OVERLAY_CALIBRATED_GRAY_BG) != 0u;
        let sil_lin = select(srgb_to_linear_scalar(0.90), srgb_to_linear_scalar(0.09), is_cal_gray);
        col = select(mix(post.backdrop_color_alpha.xyz, vec3<f32>(sil_lin), alpha), vec3<f32>(sil_lin), is_transparent_export);
    }

    // Composite Form Shadow (cool slate) vs Cast Shadow (warm amber) ON TOP of color, OKLab, and Notan modes.
    if ((overlay_flags & POST_OVERLAY_FORM_VS_CAST_SHADOW) != 0u && alpha > 0.01) {
        let mask_scale = select(1.0, 1.0 / max(alpha, 0.05), is_transparent_export);
        let form_w = clamp(mrt_masks.g * mask_scale, 0.0, 1.0);
        let cast_w = clamp(mrt_masks.b * mask_scale, 0.0, 1.0);
        let cool_form = vec3<f32>(0.052, 0.145, 0.340);
        let warm_cast = vec3<f32>(0.410, 0.130, 0.025);
        col = mix(col, cool_form, form_w * 0.52);
        col = mix(col, warm_cast, cast_w * 0.58);
    }

    // Composite sleek continuous Terminator highlight ON TOP of value/tonemap modes.
    if ((overlay_flags & POST_OVERLAY_TERMINATOR) != 0u) {
        let t_weight = clamp(term_mask * post.value_notan_params.z * step(0.5, alpha), 0.0, 1.0);
        col = mix(col, post.terminator_color_squint.xyz, t_weight);
    }

    // Composite Diegetic 3D Light Gizmo overlay ON TOP (snapshots pass gizmos=None so PNG exports stay clean).
    var out_alpha = select(1.0, alpha, is_transparent_export);
    if (is_transparent_export && alpha < 0.01 && gizmo_sample.a <= 0.001) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    if (gizmo_sample.a > 0.001) {
        let g_a = clamp(gizmo_sample.a, 0.0, 1.0);
        if (is_transparent_export) {
            let new_a = g_a + alpha * (1.0 - g_a);
            let premul = gizmo_sample.rgb + (col * alpha) * (1.0 - g_a);
            col = premul / max(new_a, 1e-4);
            out_alpha = new_a;
        } else {
            col = col * (1.0 - g_a) + gizmo_sample.rgb;
        }
    }

    // Optional #808080 calibrated outer border frame (10px).
    if ((overlay_flags & POST_OVERLAY_CALIBRATED_GRAY_FRAME) != 0u && !is_transparent_export) {
        let px = in.clip_pos.xy;
        let w = post.resolution_info.x;
        let h = post.resolution_info.y;
        let on_border = px.x < 10.0 || px.y < 10.0 || px.x > (w - 10.0) || px.y > (h - 10.0);
        if (on_border) {
            col = vec3<f32>(srgb_to_linear_scalar(128.0 / 255.0));
        }
    }

    if (post.modes_packed.w == 1u) {
        col = linear_to_srgb3(col);
    }

    return vec4<f32>(col, out_alpha);
}
