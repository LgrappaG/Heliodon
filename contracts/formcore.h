#pragma once
/**
 * @file formcore.h
 * @brief Locked C99/C11 FFI contract for `crates/formcore-ffi` (`formcore.dll` / `libformcore.so`).
 *
 * SAFETY & PANIC INVARIANT:
 *   Every `extern "C"` entrypoint MUST execute inside `std::panic::catch_unwind`.
 *   A Rust panic MUST NEVER unwind across the FFI boundary into Krita or Android JVM;
 *   on panic it sets the per-context error message and returns `FC_ERR_PANIC_CAUGHT`.
 *
 * HYBRID ABI:
 *   - Hot 60-240Hz stylus/mouse interactions use zero-allocation scalar/pointer setters.
 *   - Preset sync, state snapshots, undo/redo, and bulk mutations use UTF-8 JSON.
 */

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef _WIN32
  #ifdef FORMCORE_EXPORTS
    #define FC_API __declspec(dllexport)
  #else
    #define FC_API __declspec(dllimport)
  #endif
#else
  #define FC_API __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif

#define FC_ABI_VERSION 1u

typedef enum FcStatus {
    FC_OK                   = 0,
    FC_ERR_NULL_PTR         = 1,
    FC_ERR_INVALID_ARG      = 2,
    FC_ERR_INVALID_UTF8     = 3,
    FC_ERR_JSON_PARSE       = 4,
    FC_ERR_GPU_INIT         = 5,
    FC_ERR_ASSET_NOT_FOUND  = 6,
    FC_ERR_IO               = 7,
    FC_ERR_BUFFER_TOO_SMALL = 8,
    FC_ERR_UNSUPPORTED      = 9,
    FC_ERR_PANIC_CAUGHT     = -99
} FcStatus;

typedef enum FcParamId {
    /* Float32 parameters (fc_set_param_f32) */
    FC_PARAM_KEY_AZIMUTH_DEG        = 1,
    FC_PARAM_KEY_ELEVATION_DEG      = 2,
    FC_PARAM_KEY_INTENSITY          = 3,
    FC_PARAM_KEY_KELVIN             = 4,
    FC_PARAM_EXPOSURE_EV            = 5,
    FC_PARAM_HDRI_ROTATION_DEG      = 6,
    FC_PARAM_HDRI_INTENSITY         = 7,
    FC_PARAM_NOTAN_THRESHOLD_BIAS   = 8,
    FC_PARAM_SQUINT_AMOUNT          = 9,
    FC_PARAM_LENS_MM                = 10,
    FC_PARAM_TURNTABLE_YAW_DEG      = 11,
    FC_PARAM_TURNTABLE_PITCH_DEG    = 12,
    FC_PARAM_TURNTABLE_ROLL_DEG     = 13,
    FC_PARAM_MATERIAL_ROUGHNESS     = 14,
    FC_PARAM_MATERIAL_SSS_WEIGHT    = 15,
    FC_PARAM_MATERIAL_FRESNEL_RIM   = 16,
    FC_PARAM_HEMI_INTENSITY         = 17,
    FC_PARAM_BLOCKER_AZIMUTH_DEG    = 18,
    FC_PARAM_BLOCKER_ELEVATION_DEG  = 19,
    FC_PARAM_BLOCKER_SIZE           = 20,
    FC_PARAM_LIGHT_SOFTNESS         = 21,
    FC_PARAM_GOBO_SCALE             = 22,
    FC_PARAM_GOBO_ROTATION_DEG      = 23,
    FC_PARAM_GOBO_SOFTNESS          = 24,
    FC_PARAM_TOON_HARDNESS          = 25,
    FC_PARAM_HAIR_ANISOTROPY        = 26,
    FC_PARAM_CLOTH_SHEEN            = 27,
    FC_PARAM_CERAMIC_CLEARCOAT      = 28,
    FC_PARAM_LOOMIS_OFFSET_Y        = 29,
    FC_PARAM_LOOMIS_SCALE           = 30,
    FC_PARAM_GRID_OPACITY           = 31,
    FC_PARAM_REF_OPACITY            = 32,
    FC_PARAM_REF_SPLIT_POS          = 33,
    FC_PARAM_REF_PAN_X              = 34,
    FC_PARAM_REF_PAN_Y              = 35,
    FC_PARAM_REF_ZOOM               = 36,

    /* Uint32 / enum / bool parameters (fc_set_param_u32) */
    FC_PARAM_VALUE_MODE             = 100, /* 0=Off, 1=Rec709, 2=OKLab, 3=Notan2T, 4=Notan3T, 5=Notan5T, 6=Silhouette */
    FC_PARAM_MATERIAL_PRESET        = 101, /* 0=MatteClay, 1=SkinSSS, 2=Metallic, 3=Fresnel, 4=Custom, 5=Toon, 6=Hair, 7=Cloth, 8=Ceramic, 9=MatCap */
    FC_PARAM_HDRI_INDEX             = 102, /* 0..3 procedural HDRIs, 4=custom */
    FC_PARAM_PROJECTION_MODE        = 103, /* 0=Perspective, 1=Orthographic */
    FC_PARAM_TONEMAP_MODE           = 104, /* 0=Neutral, 1=AgX */
    FC_PARAM_TERMINATOR_ENABLED     = 105, /* 0|1 */
    FC_PARAM_SQUINT_ENABLED         = 106, /* 0|1 */
    FC_PARAM_CALIBRATED_GRAY_BG     = 107, /* 0|1 (#808080 viewport backdrop) */
    FC_PARAM_CALIBRATED_GRAY_FRAME  = 108, /* 0|1 (#808080 calibrated border frame) */
    FC_PARAM_FLIP_H                 = 109, /* 0|1 */
    FC_PARAM_CAMERA_LOCK            = 110, /* 0|1 */
    FC_PARAM_PLANAR_SHADING         = 111, /* 0|1 */
    FC_PARAM_GROUND_PLANE           = 112, /* 0|1 */
    FC_PARAM_SHADOW_BLOCKER         = 113, /* 0|1 */
    FC_PARAM_GIZMOS_VISIBLE         = 114, /* 0|1 */
    FC_PARAM_GIZMOS_AUTO_HIDE       = 115, /* 0|1 */
    FC_PARAM_HEMI_ENABLED           = 116, /* 0|1 */
    FC_PARAM_GOBO_MODE              = 117, /* 0=Off, 1=Window, 2=Blinds, 3=Foliage, 4=Arch, 5=Custom */
    FC_PARAM_WARM_KEY_COOL_BOUNCE   = 118, /* 0|1 */
    FC_PARAM_FORM_VS_CAST_SHADOW    = 119, /* 0|1 */
    FC_PARAM_TOON_STEPS             = 120, /* 2..6 */
    FC_PARAM_MATCAP_PRESET          = 121, /* 0..3 built-in, 4=custom PNG */
    FC_PARAM_LOOMIS_GUIDES_ENABLED  = 122, /* 0|1 */
    FC_PARAM_PERSPECTIVE_GRID_MODE  = 123, /* 0=Off, 1=Horizon, 2=Grid1p, 3=Grid2p */
    FC_PARAM_REF_VIEW_MODE          = 124, /* 0=Off, 1=Underlay, 2=Overlay, 3=Diptych */
    FC_PARAM_REF_FILTER_ENABLED     = 125, /* 0|1 */
    FC_PARAM_REF_LOCK_PAN_ZOOM      = 126, /* 0|1 */
    FC_PARAM_REF_LIGHT_IS_RIM       = 127  /* 0|1 */
} FcParamId;

typedef enum FcRigRegion {
    FC_RIG_HEAD       = 0,
    FC_RIG_NECK       = 1,
    FC_RIG_EYE_L      = 2,
    FC_RIG_EYE_R      = 3,
    FC_RIG_SHOULDER_L = 4,
    FC_RIG_SHOULDER_R = 5
} FcRigRegion;

typedef struct FcContext FcContext;

typedef struct FcFrameInfo {
    uint64_t frame_seq;
    uint32_t width_px;
    uint32_t height_px;
    uint32_t stride_bytes; /* Always width_px * 4 (Rust unpacks wgpu 256B row alignment) */
    uint32_t tier_level;   /* 1 = Rgba16Float HDR, 2 = Rgba8Unorm fallback */
    bool     has_new_frame;
} FcFrameInfo;

typedef struct FcCanvasSample {
    uint8_t  key_rgba[4];
    uint8_t  mid_rgba[4];
    uint8_t  shadow_rgba[4];
    uint32_t estimated_kelvin;
    bool     applied_to_rig;
} FcCanvasSample;

typedef struct FcPickedPixel {
    uint8_t r;
    uint8_t g;
    uint8_t b;
    uint8_t a;
    float   oklab_l_pct;
    float   h_deg;
    float   s_pct;
    float   l_pct;
    char    hex[8];
    bool    valid;
} FcPickedPixel;

typedef struct FcGizmoHoverInfo {
    int32_t  hovered_light_idx;
    int32_t  selected_light_idx;
    int32_t  dragging_light_idx;
    uint32_t kind;
    uint32_t kelvin;
    uint32_t intensity_pct;
    float    screen_x;
    float    screen_y;
    bool     occluded;
    bool     visible;
} FcGizmoHoverInfo;

/* --- ABI & Error Diagnostics --- */
FC_API uint32_t fc_version_abi(void);
FC_API size_t   fc_last_error_message(const FcContext* ctx, char* out_buf, size_t buf_len);

/* --- Lifecycle & Offscreen Render Thread / Mailbox (Krita Option 5-B) --- */
FC_API FcStatus fc_create_offscreen(
    uint32_t width_px,
    uint32_t height_px,
    float dpr,
    const char* data_dir_utf8,
    FcContext** out_ctx
);

FC_API FcStatus fc_destroy(FcContext* ctx);
FC_API FcStatus fc_resize(FcContext* ctx, uint32_t width_px, uint32_t height_px, float dpr);
FC_API FcStatus fc_request_render(FcContext* ctx);

/**
 * Copies the latest completed tightly-packed RGBA8 frame (`width_px * height_px * 4`)
 * from the double-buffered staging mailbox into `out_rgba`. Never blocks on GPU work.
 */
FC_API FcStatus fc_poll_frame_rgba8(
    FcContext* ctx,
    uint8_t* out_rgba,
    size_t out_capacity,
    FcFrameInfo* out_info
);

/**
 * Renders an on-demand PNG (with optional transparent silhouette alpha) for
 * Krita clipboard `paste_as_reference` or `PaintLayer` stamping. Free with `fc_free_bytes`.
 */
FC_API FcStatus fc_render_snapshot_png(
    FcContext* ctx,
    uint32_t width_px,
    uint32_t height_px,
    bool transparent_bg,
    uint8_t** out_png_bytes,
    size_t* out_len
);

FC_API void fc_free_bytes(uint8_t* ptr, size_t len);

/* --- Hot Interactive Setters (Zero-Alloc 240Hz Stylus/Mouse Safe) --- */
FC_API FcStatus fc_camera_orbit(FcContext* ctx, float delta_yaw_rad, float delta_pitch_rad);
FC_API FcStatus fc_camera_zoom(FcContext* ctx, float delta_zoom);
FC_API FcStatus fc_camera_pan(FcContext* ctx, float delta_x, float delta_y);
FC_API FcStatus fc_camera_reset(FcContext* ctx);

FC_API FcStatus fc_set_light_spherical(
    FcContext* ctx,
    uint32_t light_idx,
    float azimuth_deg,
    float elevation_deg,
    float intensity
);

FC_API FcStatus fc_set_param_f32(FcContext* ctx, uint32_t param_id, float value);
FC_API FcStatus fc_set_param_u32(FcContext* ctx, uint32_t param_id, uint32_t value);

FC_API FcStatus fc_set_rig_bone_euler(
    FcContext* ctx,
    uint32_t region,
    float yaw_deg,
    float pitch_deg,
    float roll_deg
);

/* --- Bulk State Snapshot / Patch (UTF-8 JSON matching `state_schema.json`) --- */
FC_API FcStatus fc_apply_state_json(FcContext* ctx, const char* json_utf8, size_t json_len);
FC_API FcStatus fc_export_state_json(
    const FcContext* ctx,
    char* out_buf,
    size_t buf_len,
    size_t* out_written
);

/* --- Asset & Krita Canvas Telemetry --- */
FC_API FcStatus fc_load_asset_by_id(FcContext* ctx, const char* asset_id_utf8);
FC_API FcStatus fc_import_asset_file(
    FcContext* ctx,
    const char* path_utf8,
    char* out_asset_id_buf,
    size_t out_cap
);

/**
 * Extracts 3 OKLab light/mid/shadow swatches from Krita `activeDocument().thumbnail(64,64)`
 * RGBA8 bytes. When `auto_apply` is true, immediately applies a reversible Key/Ambient tint.
 */
FC_API FcStatus fc_sample_canvas_rgba(
    FcContext* ctx,
    const uint8_t* rgba8,
    uint32_t width,
    uint32_t height,
    bool auto_apply,
    FcCanvasSample* out_sample
);

/* --- Shared Cross-App Atomic Presets & Opt-In Session Sync --- */
FC_API FcStatus fc_preset_list_json(
    const FcContext* ctx,
    char* out_buf,
    size_t buf_len,
    size_t* out_written
);

FC_API FcStatus fc_preset_save_atomic(
    FcContext* ctx,
    const char* name_utf8,
    const char* category_utf8,
    char* out_preset_id_buf,
    size_t out_cap
);

FC_API FcStatus fc_preset_load(FcContext* ctx, const char* preset_id_utf8);
FC_API FcStatus fc_preset_delete(FcContext* ctx, const char* preset_id_utf8);

/**
 * Reads/writes opt-in `%APPDATA%\Heliodon\session.json` atomically (`.tmp -> rename`).
 * `fc_session_sync_read` returns `out_applied = true` only if `revision` increased and
 * `source_app != current_app` (prevents PC <-> Krita feedback loops).
 */
FC_API FcStatus fc_session_sync_read(FcContext* ctx, bool* out_applied);
FC_API FcStatus fc_session_sync_write(FcContext* ctx);

/* --- Wave 1 Ergonomics, Undo/Redo, Non-Blocking Snapshot & Diegetic Gizmo Hooks --- */
FC_API FcStatus fc_render_png_rgba(
    FcContext* ctx,
    uint32_t width_px,
    uint32_t height_px,
    bool transparent_bg,
    uint8_t** out_png_bytes,
    size_t* out_len
);
FC_API FcStatus fc_snapshot_png_begin(
    FcContext* ctx,
    uint32_t width_px,
    uint32_t height_px,
    bool transparent_bg,
    uint64_t* out_job_id
);
FC_API FcStatus fc_snapshot_png_poll(
    FcContext* ctx,
    uint64_t job_id,
    bool* out_ready,
    uint8_t** out_png_bytes,
    size_t* out_len
);

FC_API FcStatus fc_pick_pixel(
    FcContext* ctx,
    uint32_t x_px,
    uint32_t y_px,
    FcPickedPixel* out_pixel
);

FC_API FcStatus fc_begin_gesture(FcContext* ctx);
FC_API FcStatus fc_commit_gesture(FcContext* ctx);
FC_API FcStatus fc_undo(FcContext* ctx, bool* out_changed);
FC_API FcStatus fc_redo(FcContext* ctx, bool* out_changed);

FC_API FcStatus fc_camera_slot_save(FcContext* ctx, uint32_t slot_idx);
FC_API FcStatus fc_camera_slot_recall(FcContext* ctx, uint32_t slot_idx, bool* out_recalled);

FC_API FcStatus fc_sample_canvas_preview(
    FcContext* ctx,
    const uint8_t* rgba8,
    uint32_t width,
    uint32_t height,
    FcCanvasSample* out_sample
);
FC_API FcStatus fc_sample_canvas_apply(FcContext* ctx);
FC_API FcStatus fc_sample_canvas_undo(FcContext* ctx);

FC_API FcStatus fc_set_color_hex(FcContext* ctx, uint32_t color_slot, const char* hex_utf8);

FC_API FcStatus fc_gizmo_pointer_move(
    FcContext* ctx,
    float x_logical,
    float y_logical,
    float view_w,
    float view_h,
    bool shift_held,
    bool alt_held,
    bool ctrl_held,
    bool* out_redraw
);
FC_API FcStatus fc_gizmo_pointer_down(
    FcContext* ctx,
    float x_logical,
    float y_logical,
    float view_w,
    float view_h,
    uint32_t button,
    bool shift_held,
    bool alt_held,
    bool ctrl_held,
    int32_t* out_hit_light
);
FC_API FcStatus fc_gizmo_pointer_up(FcContext* ctx);
FC_API FcStatus fc_gizmo_pointer_leave(FcContext* ctx);
FC_API FcStatus fc_gizmo_scroll_intensity(FcContext* ctx, float delta_steps);
FC_API FcStatus fc_gizmo_place_highlight(
    FcContext* ctx,
    float x_logical,
    float y_logical,
    float view_w,
    float view_h,
    bool* out_hit
);
FC_API FcStatus fc_gizmo_tick_fade(FcContext* ctx, float dt_ms, bool* out_animating);
FC_API FcStatus fc_gizmo_get_hover_info(
    const FcContext* ctx,
    float view_w,
    float view_h,
    FcGizmoHoverInfo* out_info
);
FC_API FcStatus fc_gizmo_toggle_solo(FcContext* ctx, uint32_t light_idx);
FC_API FcStatus fc_gizmo_toggle_mute(FcContext* ctx, uint32_t light_idx);
FC_API FcStatus fc_gizmo_set_kind(FcContext* ctx, uint32_t light_idx, uint32_t kind);
FC_API FcStatus fc_set_viewport_transparent(FcContext* ctx, bool transparent);

/* --- Wave 1A: Gobo / MatCap PNG Textures, iTXt State Cards & 3-Slot Contact Sheet --- */
FC_API FcStatus fc_load_gobo_png(
    FcContext* ctx,
    const uint8_t* png_bytes,
    size_t png_len,
    const char* asset_id_utf8
);
FC_API FcStatus fc_clear_gobo_png(FcContext* ctx);
FC_API FcStatus fc_load_matcap_png(
    FcContext* ctx,
    const uint8_t* png_bytes,
    size_t png_len,
    const char* asset_id_utf8
);
FC_API FcStatus fc_clear_matcap_png(FcContext* ctx);
FC_API FcStatus fc_render_contact_sheet_png(
    FcContext* ctx,
    uint32_t tile_width_px,
    uint32_t tile_height_px,
    bool transparent_bg,
    uint8_t** out_png_bytes,
    size_t* out_len
);
FC_API FcStatus fc_render_contact_sheet_rgba(
    FcContext* ctx,
    uint32_t tile_width_px,
    uint32_t tile_height_px,
    bool transparent_bg,
    uint8_t** out_rgba_bytes,
    size_t* out_len,
    uint32_t* out_total_width_px,
    uint32_t* out_total_height_px
);
FC_API FcStatus fc_parse_png_state_json(
    const FcContext* ctx,
    const uint8_t* png_bytes,
    size_t png_len,
    char* out_buf,
    size_t buf_len,
    size_t* out_written,
    bool* out_found
);
FC_API FcStatus fc_export_png_with_state(
    FcContext* ctx,
    uint32_t width_px,
    uint32_t height_px,
    bool transparent_bg,
    uint8_t** out_png_bytes,
    size_t* out_len
);

/* --- Wave 1B: GPU Reference Photo Texture, Zero-ML Lighting Analysis & Pin Key Estimation --- */
FC_API FcStatus fc_load_ref_photo_png(
    FcContext* ctx,
    const uint8_t* png_bytes,
    size_t png_len
);
FC_API FcStatus fc_load_ref_photo_rgba(
    FcContext* ctx,
    const uint8_t* rgba8,
    uint32_t width,
    uint32_t height
);
FC_API FcStatus fc_clear_ref_photo(FcContext* ctx);
FC_API FcStatus fc_analyze_ref_photo(
    const FcContext* ctx,
    char* out_buf,
    size_t buf_len,
    size_t* out_written
);
FC_API FcStatus fc_estimate_key_from_pins(
    const FcContext* ctx,
    float highlight_u,
    float highlight_v,
    float shadow_u,
    float shadow_v,
    bool is_rim,
    float* out_azimuth_deg,
    float* out_elevation_deg
);

/* --- Wave 2: 4-Slot Scene, Hand Socket Props, Diegetic Transform & Hand Rig Parity --- */
FC_API FcStatus fc_load_slot_mesh_bytes(
    FcContext* ctx,
    uint32_t slot_idx,
    const char* ext_utf8,
    const uint8_t* bytes,
    size_t bytes_len,
    const char* asset_id_utf8
);
FC_API FcStatus fc_load_slot_builtin_asset(
    FcContext* ctx,
    uint32_t slot_idx,
    const char* asset_id_utf8
);
FC_API FcStatus fc_clear_slot(FcContext* ctx, uint32_t slot_idx);
FC_API FcStatus fc_set_slot_transform(
    FcContext* ctx,
    uint32_t slot_idx,
    float pos_x,
    float pos_y,
    float pos_z,
    float rot_x_deg,
    float rot_y_deg,
    float rot_z_deg,
    float scale
);
FC_API FcStatus fc_set_slot_socket(
    FcContext* ctx,
    uint32_t slot_idx,
    uint32_t socket_kind,
    int32_t host_slot_idx
);
FC_API FcStatus fc_set_active_slot(FcContext* ctx, uint32_t slot_idx);
FC_API FcStatus fc_set_transform_mode(FcContext* ctx, uint32_t mode);

FC_API FcStatus fc_pick_scene_slot(
    FcContext* ctx,
    float x_logical,
    float y_logical,
    float view_w,
    float view_h,
    int32_t* out_slot_idx
);
FC_API FcStatus fc_transform_drag_begin(
    FcContext* ctx,
    float x_logical,
    float y_logical,
    float view_w,
    float view_h,
    int32_t* out_axis
);
FC_API FcStatus fc_transform_drag_move(
    FcContext* ctx,
    float x_logical,
    float y_logical,
    float view_w,
    float view_h,
    bool shift_held,
    bool* out_changed
);
FC_API FcStatus fc_transform_drag_end(FcContext* ctx, bool* out_committed);

FC_API FcStatus fc_set_hand_pose_json(
    FcContext* ctx,
    const char* json_utf8,
    size_t json_len
);
FC_API FcStatus fc_get_hand_pose_json(
    const FcContext* ctx,
    char* out_buf,
    size_t buf_len,
    size_t* out_written
);
FC_API FcStatus fc_apply_hand_preset(FcContext* ctx, const char* preset_id_utf8);
FC_API FcStatus fc_hand_finger_drag(
    FcContext* ctx,
    uint32_t finger_idx,
    float delta_y,
    bool shift_held
);
FC_API FcStatus fc_save_custom_hand_pose(
    FcContext* ctx,
    const char* name_utf8,
    char* out_id_buf,
    size_t out_cap
);
FC_API FcStatus fc_list_custom_hand_poses_json(
    const FcContext* ctx,
    char* out_buf,
    size_t buf_len,
    size_t* out_written
);
FC_API FcStatus fc_delete_custom_hand_pose(FcContext* ctx, const char* pose_id_utf8);

#ifdef __cplusplus
}
#endif
