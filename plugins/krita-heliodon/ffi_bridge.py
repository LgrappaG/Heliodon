"""ctypes C99 ABI bridge matching `contracts/formcore.h` 1:1."""

from __future__ import annotations

import ctypes
import json
import os
import sys
from ctypes import (
    POINTER,
    Structure,
    c_bool,
    c_char,
    c_char_p,
    c_float,
    c_int,
    c_int32,
    c_size_t,
    c_uint8,
    c_uint32,
    c_uint64,
    c_void_p,
    create_string_buffer,
)
from dataclasses import dataclass
from pathlib import Path
from typing import Any

FC_ABI_VERSION = 1


class FcStatus:
    OK = 0
    ERR_NULL_PTR = 1
    ERR_INVALID_ARG = 2
    ERR_INVALID_UTF8 = 3
    ERR_JSON_PARSE = 4
    ERR_GPU_INIT = 5
    ERR_ASSET_NOT_FOUND = 6
    ERR_IO = 7
    ERR_BUFFER_TOO_SMALL = 8
    ERR_UNSUPPORTED = 9
    ERR_PANIC_CAUGHT = -99


class FcParamId:
    KEY_AZIMUTH_DEG = 1
    KEY_ELEVATION_DEG = 2
    KEY_INTENSITY = 3
    KEY_KELVIN = 4
    EXPOSURE_EV = 5
    HDRI_ROTATION_DEG = 6
    HDRI_INTENSITY = 7
    NOTAN_THRESHOLD_BIAS = 8
    SQUINT_AMOUNT = 9
    LENS_MM = 10
    TURNTABLE_YAW_DEG = 11
    TURNTABLE_PITCH_DEG = 12
    TURNTABLE_ROLL_DEG = 13
    MATERIAL_ROUGHNESS = 14
    MATERIAL_SSS_WEIGHT = 15
    MATERIAL_FRESNEL_RIM = 16
    HEMI_INTENSITY = 17
    BLOCKER_AZIMUTH_DEG = 18
    BLOCKER_ELEVATION_DEG = 19
    BLOCKER_SIZE = 20
    LIGHT_SOFTNESS = 21
    GOBO_SCALE = 22
    GOBO_ROTATION_DEG = 23
    GOBO_SOFTNESS = 24
    TOON_HARDNESS = 25
    HAIR_ANISOTROPY = 26
    CLOTH_SHEEN = 27
    CERAMIC_CLEARCOAT = 28
    LOOMIS_OFFSET_Y = 29
    LOOMIS_SCALE = 30
    GRID_OPACITY = 31
    REF_OPACITY = 32
    REF_SPLIT_POS = 33
    REF_PAN_X = 34
    REF_PAN_Y = 35
    REF_ZOOM = 36

    VALUE_MODE = 100
    MATERIAL_PRESET = 101
    HDRI_INDEX = 102
    PROJECTION_MODE = 103
    TONEMAP_MODE = 104
    TERMINATOR_ENABLED = 105
    SQUINT_ENABLED = 106
    CALIBRATED_GRAY_BG = 107
    CALIBRATED_GRAY_FRAME = 108
    FLIP_H = 109
    CAMERA_LOCK = 110
    PLANAR_SHADING = 111
    GROUND_PLANE = 112
    SHADOW_BLOCKER = 113
    GIZMOS_VISIBLE = 114
    GIZMOS_AUTO_HIDE = 115
    HEMI_ENABLED = 116
    GOBO_MODE = 117
    WARM_KEY_COOL_BOUNCE = 118
    FORM_VS_CAST_SHADOW = 119
    TOON_STEPS = 120
    MATCAP_PRESET = 121
    LOOMIS_GUIDES_ENABLED = 122
    PERSPECTIVE_GRID_MODE = 123
    REF_VIEW_MODE = 124
    REF_FILTER_ENABLED = 125
    REF_LOCK_PAN_ZOOM = 126
    REF_LIGHT_IS_RIM = 127


class FcRigRegion:
    HEAD = 0
    NECK = 1
    EYE_L = 2
    EYE_R = 3
    SHOULDER_L = 4
    SHOULDER_R = 5


class FcFrameInfo(Structure):
    _fields_ = [
        ("frame_seq", c_uint64),
        ("width_px", c_uint32),
        ("height_px", c_uint32),
        ("stride_bytes", c_uint32),
        ("tier_level", c_uint32),
        ("has_new_frame", c_bool),
    ]


class FcCanvasSample(Structure):
    _fields_ = [
        ("key_rgba", c_uint8 * 4),
        ("mid_rgba", c_uint8 * 4),
        ("shadow_rgba", c_uint8 * 4),
        ("estimated_kelvin", c_uint32),
        ("applied_to_rig", c_bool),
    ]


class FcPickedPixel(Structure):
    _fields_ = [
        ("r", c_uint8),
        ("g", c_uint8),
        ("b", c_uint8),
        ("a", c_uint8),
        ("oklab_l_pct", c_float),
        ("h_deg", c_float),
        ("s_pct", c_float),
        ("l_pct", c_float),
        ("hex", c_char * 8),
        ("valid", c_bool),
    ]


class FcGizmoHoverInfo(Structure):
    _fields_ = [
        ("hovered_light_idx", c_int32),
        ("selected_light_idx", c_int32),
        ("dragging_light_idx", c_int32),
        ("kind", c_uint32),
        ("kelvin", c_uint32),
        ("intensity_pct", c_uint32),
        ("screen_x", c_float),
        ("screen_y", c_float),
        ("occluded", c_bool),
        ("visible", c_bool),
    ]


@dataclass
class PolledFrame:
    frame_seq: int
    width: int
    height: int
    stride_bytes: int
    tier_level: int
    rgba8: bytes


@dataclass
class CanvasSampleSwatches:
    key_rgba: tuple[int, int, int, int]
    mid_rgba: tuple[int, int, int, int]
    shadow_rgba: tuple[int, int, int, int]
    estimated_kelvin: int
    applied_to_rig: bool


@dataclass
class PickedPixel:
    r: int
    g: int
    b: int
    a: int
    oklab_l_pct: float
    h_deg: float
    s_pct: float
    l_pct: float
    hex: str
    valid: bool


@dataclass
class GizmoHoverInfo:
    hovered_light_idx: int
    selected_light_idx: int
    dragging_light_idx: int
    kind: int
    kelvin: int
    intensity_pct: int
    screen_x: float
    screen_y: float
    occluded: bool
    visible: bool


class FormCoreError(RuntimeError):
    def __init__(self, status: int, message: str) -> None:
        super().__init__(f"formcore error {status}: {message}")
        self.status = status
        self.message = message


ALL_CONTRACT_SYMBOLS = (
    "fc_version_abi",
    "fc_last_error_message",
    "fc_create_offscreen",
    "fc_destroy",
    "fc_resize",
    "fc_request_render",
    "fc_poll_frame_rgba8",
    "fc_render_snapshot_png",
    "fc_free_bytes",
    "fc_camera_orbit",
    "fc_camera_zoom",
    "fc_camera_pan",
    "fc_camera_reset",
    "fc_set_light_spherical",
    "fc_set_param_f32",
    "fc_set_param_u32",
    "fc_set_rig_bone_euler",
    "fc_apply_state_json",
    "fc_export_state_json",
    "fc_load_asset_by_id",
    "fc_import_asset_file",
    "fc_sample_canvas_rgba",
    "fc_preset_list_json",
    "fc_preset_save_atomic",
    "fc_preset_load",
    "fc_preset_delete",
    "fc_session_sync_read",
    "fc_session_sync_write",
    "fc_render_png_rgba",
    "fc_snapshot_png_begin",
    "fc_snapshot_png_poll",
    "fc_pick_pixel",
    "fc_begin_gesture",
    "fc_commit_gesture",
    "fc_undo",
    "fc_redo",
    "fc_camera_slot_save",
    "fc_camera_slot_recall",
    "fc_sample_canvas_preview",
    "fc_sample_canvas_apply",
    "fc_sample_canvas_undo",
    "fc_set_color_hex",
    "fc_gizmo_pointer_move",
    "fc_gizmo_pointer_down",
    "fc_gizmo_pointer_up",
    "fc_gizmo_pointer_leave",
    "fc_gizmo_scroll_intensity",
    "fc_gizmo_place_highlight",
    "fc_gizmo_tick_fade",
    "fc_gizmo_get_hover_info",
    "fc_gizmo_toggle_solo",
    "fc_gizmo_toggle_mute",
    "fc_gizmo_set_kind",
    "fc_set_viewport_transparent",
    "fc_load_gobo_png",
    "fc_clear_gobo_png",
    "fc_load_matcap_png",
    "fc_clear_matcap_png",
    "fc_render_contact_sheet_png",
    "fc_render_contact_sheet_rgba",
    "fc_parse_png_state_json",
    "fc_export_png_with_state",
    "fc_load_ref_photo_png",
    "fc_load_ref_photo_rgba",
    "fc_clear_ref_photo",
    "fc_analyze_ref_photo",
    "fc_estimate_key_from_pins",
    "fc_load_slot_mesh_bytes",
    "fc_load_slot_builtin_asset",
    "fc_clear_slot",
    "fc_set_slot_transform",
    "fc_set_slot_socket",
    "fc_set_active_slot",
    "fc_set_transform_mode",
    "fc_pick_scene_slot",
    "fc_transform_drag_begin",
    "fc_transform_drag_move",
    "fc_transform_drag_end",
    "fc_set_hand_pose_json",
    "fc_get_hand_pose_json",
    "fc_apply_hand_preset",
    "fc_hand_finger_drag",
    "fc_save_custom_hand_pose",
    "fc_list_custom_hand_poses_json",
    "fc_delete_custom_hand_pose",
)


def _bind_library(lib: ctypes.CDLL) -> None:
    lib.fc_version_abi.argtypes = []
    lib.fc_version_abi.restype = c_uint32

    lib.fc_last_error_message.argtypes = [c_void_p, POINTER(c_char), c_size_t]
    lib.fc_last_error_message.restype = c_size_t

    lib.fc_create_offscreen.argtypes = [
        c_uint32,
        c_uint32,
        c_float,
        c_char_p,
        POINTER(c_void_p),
    ]
    lib.fc_create_offscreen.restype = c_int

    lib.fc_destroy.argtypes = [c_void_p]
    lib.fc_destroy.restype = c_int

    lib.fc_resize.argtypes = [c_void_p, c_uint32, c_uint32, c_float]
    lib.fc_resize.restype = c_int

    lib.fc_request_render.argtypes = [c_void_p]
    lib.fc_request_render.restype = c_int

    lib.fc_poll_frame_rgba8.argtypes = [
        c_void_p,
        POINTER(c_uint8),
        c_size_t,
        POINTER(FcFrameInfo),
    ]
    lib.fc_poll_frame_rgba8.restype = c_int

    lib.fc_render_snapshot_png.argtypes = [
        c_void_p,
        c_uint32,
        c_uint32,
        c_bool,
        POINTER(POINTER(c_uint8)),
        POINTER(c_size_t),
    ]
    lib.fc_render_snapshot_png.restype = c_int

    lib.fc_render_png_rgba.argtypes = [
        c_void_p,
        c_uint32,
        c_uint32,
        c_bool,
        POINTER(POINTER(c_uint8)),
        POINTER(c_size_t),
    ]
    lib.fc_render_png_rgba.restype = c_int

    lib.fc_snapshot_png_begin.argtypes = [
        c_void_p,
        c_uint32,
        c_uint32,
        c_bool,
        POINTER(c_uint64),
    ]
    lib.fc_snapshot_png_begin.restype = c_int

    lib.fc_snapshot_png_poll.argtypes = [
        c_void_p,
        c_uint64,
        POINTER(c_bool),
        POINTER(POINTER(c_uint8)),
        POINTER(c_size_t),
    ]
    lib.fc_snapshot_png_poll.restype = c_int

    lib.fc_free_bytes.argtypes = [POINTER(c_uint8), c_size_t]
    lib.fc_free_bytes.restype = None

    lib.fc_pick_pixel.argtypes = [c_void_p, c_uint32, c_uint32, POINTER(FcPickedPixel)]
    lib.fc_pick_pixel.restype = c_int

    lib.fc_begin_gesture.argtypes = [c_void_p]
    lib.fc_begin_gesture.restype = c_int

    lib.fc_commit_gesture.argtypes = [c_void_p]
    lib.fc_commit_gesture.restype = c_int

    lib.fc_undo.argtypes = [c_void_p, POINTER(c_bool)]
    lib.fc_undo.restype = c_int

    lib.fc_redo.argtypes = [c_void_p, POINTER(c_bool)]
    lib.fc_redo.restype = c_int

    lib.fc_camera_slot_save.argtypes = [c_void_p, c_uint32]
    lib.fc_camera_slot_save.restype = c_int

    lib.fc_camera_slot_recall.argtypes = [c_void_p, c_uint32, POINTER(c_bool)]
    lib.fc_camera_slot_recall.restype = c_int

    lib.fc_camera_orbit.argtypes = [c_void_p, c_float, c_float]
    lib.fc_camera_orbit.restype = c_int

    lib.fc_camera_zoom.argtypes = [c_void_p, c_float]
    lib.fc_camera_zoom.restype = c_int

    lib.fc_camera_pan.argtypes = [c_void_p, c_float, c_float]
    lib.fc_camera_pan.restype = c_int

    lib.fc_camera_reset.argtypes = [c_void_p]
    lib.fc_camera_reset.restype = c_int

    lib.fc_set_light_spherical.argtypes = [c_void_p, c_uint32, c_float, c_float, c_float]
    lib.fc_set_light_spherical.restype = c_int

    lib.fc_set_param_f32.argtypes = [c_void_p, c_uint32, c_float]
    lib.fc_set_param_f32.restype = c_int

    lib.fc_set_param_u32.argtypes = [c_void_p, c_uint32, c_uint32]
    lib.fc_set_param_u32.restype = c_int

    lib.fc_set_rig_bone_euler.argtypes = [c_void_p, c_uint32, c_float, c_float, c_float]
    lib.fc_set_rig_bone_euler.restype = c_int

    lib.fc_set_color_hex.argtypes = [c_void_p, c_uint32, c_char_p]
    lib.fc_set_color_hex.restype = c_int

    lib.fc_apply_state_json.argtypes = [c_void_p, c_char_p, c_size_t]
    lib.fc_apply_state_json.restype = c_int

    lib.fc_export_state_json.argtypes = [
        c_void_p,
        POINTER(c_char),
        c_size_t,
        POINTER(c_size_t),
    ]
    lib.fc_export_state_json.restype = c_int

    lib.fc_load_asset_by_id.argtypes = [c_void_p, c_char_p]
    lib.fc_load_asset_by_id.restype = c_int

    lib.fc_import_asset_file.argtypes = [c_void_p, c_char_p, POINTER(c_char), c_size_t]
    lib.fc_import_asset_file.restype = c_int

    lib.fc_sample_canvas_rgba.argtypes = [
        c_void_p,
        POINTER(c_uint8),
        c_uint32,
        c_uint32,
        c_bool,
        POINTER(FcCanvasSample),
    ]
    lib.fc_sample_canvas_rgba.restype = c_int

    lib.fc_sample_canvas_preview.argtypes = [
        c_void_p,
        POINTER(c_uint8),
        c_uint32,
        c_uint32,
        POINTER(FcCanvasSample),
    ]
    lib.fc_sample_canvas_preview.restype = c_int

    lib.fc_sample_canvas_apply.argtypes = [c_void_p]
    lib.fc_sample_canvas_apply.restype = c_int

    lib.fc_sample_canvas_undo.argtypes = [c_void_p]
    lib.fc_sample_canvas_undo.restype = c_int

    lib.fc_preset_list_json.argtypes = [
        c_void_p,
        POINTER(c_char),
        c_size_t,
        POINTER(c_size_t),
    ]
    lib.fc_preset_list_json.restype = c_int

    lib.fc_preset_save_atomic.argtypes = [
        c_void_p,
        c_char_p,
        c_char_p,
        POINTER(c_char),
        c_size_t,
    ]
    lib.fc_preset_save_atomic.restype = c_int

    lib.fc_preset_load.argtypes = [c_void_p, c_char_p]
    lib.fc_preset_load.restype = c_int

    lib.fc_preset_delete.argtypes = [c_void_p, c_char_p]
    lib.fc_preset_delete.restype = c_int

    lib.fc_session_sync_read.argtypes = [c_void_p, POINTER(c_bool)]
    lib.fc_session_sync_read.restype = c_int

    lib.fc_session_sync_write.argtypes = [c_void_p]
    lib.fc_session_sync_write.restype = c_int

    lib.fc_gizmo_pointer_move.argtypes = [
        c_void_p,
        c_float,
        c_float,
        c_float,
        c_float,
        c_bool,
        c_bool,
        c_bool,
        POINTER(c_bool),
    ]
    lib.fc_gizmo_pointer_move.restype = c_int

    lib.fc_gizmo_pointer_down.argtypes = [
        c_void_p,
        c_float,
        c_float,
        c_float,
        c_float,
        c_uint32,
        c_bool,
        c_bool,
        c_bool,
        POINTER(c_int32),
    ]
    lib.fc_gizmo_pointer_down.restype = c_int

    lib.fc_gizmo_pointer_up.argtypes = [c_void_p]
    lib.fc_gizmo_pointer_up.restype = c_int

    lib.fc_gizmo_pointer_leave.argtypes = [c_void_p]
    lib.fc_gizmo_pointer_leave.restype = c_int

    lib.fc_gizmo_scroll_intensity.argtypes = [c_void_p, c_float]
    lib.fc_gizmo_scroll_intensity.restype = c_int

    lib.fc_gizmo_place_highlight.argtypes = [
        c_void_p,
        c_float,
        c_float,
        c_float,
        c_float,
        POINTER(c_bool),
    ]
    lib.fc_gizmo_place_highlight.restype = c_int

    lib.fc_gizmo_tick_fade.argtypes = [c_void_p, c_float, POINTER(c_bool)]
    lib.fc_gizmo_tick_fade.restype = c_int

    lib.fc_gizmo_get_hover_info.argtypes = [
        c_void_p,
        c_float,
        c_float,
        POINTER(FcGizmoHoverInfo),
    ]
    lib.fc_gizmo_get_hover_info.restype = c_int

    lib.fc_gizmo_toggle_solo.argtypes = [c_void_p, c_uint32]
    lib.fc_gizmo_toggle_solo.restype = c_int

    lib.fc_gizmo_toggle_mute.argtypes = [c_void_p, c_uint32]
    lib.fc_gizmo_toggle_mute.restype = c_int

    lib.fc_gizmo_set_kind.argtypes = [c_void_p, c_uint32, c_uint32]
    lib.fc_gizmo_set_kind.restype = c_int

    lib.fc_set_viewport_transparent.argtypes = [c_void_p, c_bool]
    lib.fc_set_viewport_transparent.restype = c_int

    lib.fc_load_gobo_png.argtypes = [c_void_p, POINTER(c_uint8), c_size_t, c_char_p]
    lib.fc_load_gobo_png.restype = c_int

    lib.fc_clear_gobo_png.argtypes = [c_void_p]
    lib.fc_clear_gobo_png.restype = c_int

    lib.fc_load_matcap_png.argtypes = [c_void_p, POINTER(c_uint8), c_size_t, c_char_p]
    lib.fc_load_matcap_png.restype = c_int

    lib.fc_clear_matcap_png.argtypes = [c_void_p]
    lib.fc_clear_matcap_png.restype = c_int

    lib.fc_render_contact_sheet_png.argtypes = [
        c_void_p,
        c_uint32,
        c_uint32,
        c_bool,
        POINTER(POINTER(c_uint8)),
        POINTER(c_size_t),
    ]
    lib.fc_render_contact_sheet_png.restype = c_int

    lib.fc_render_contact_sheet_rgba.argtypes = [
        c_void_p,
        c_uint32,
        c_uint32,
        c_bool,
        POINTER(POINTER(c_uint8)),
        POINTER(c_size_t),
        POINTER(c_uint32),
        POINTER(c_uint32),
    ]
    lib.fc_render_contact_sheet_rgba.restype = c_int

    lib.fc_parse_png_state_json.argtypes = [
        c_void_p,
        POINTER(c_uint8),
        c_size_t,
        POINTER(c_char),
        c_size_t,
        POINTER(c_size_t),
        POINTER(c_bool),
    ]
    lib.fc_parse_png_state_json.restype = c_int

    lib.fc_export_png_with_state.argtypes = [
        c_void_p,
        c_uint32,
        c_uint32,
        c_bool,
        POINTER(POINTER(c_uint8)),
        POINTER(c_size_t),
    ]
    lib.fc_export_png_with_state.restype = c_int

    lib.fc_load_ref_photo_png.argtypes = [c_void_p, POINTER(c_uint8), c_size_t]
    lib.fc_load_ref_photo_png.restype = c_int

    lib.fc_load_ref_photo_rgba.argtypes = [
        c_void_p,
        POINTER(c_uint8),
        c_uint32,
        c_uint32,
    ]
    lib.fc_load_ref_photo_rgba.restype = c_int

    lib.fc_clear_ref_photo.argtypes = [c_void_p]
    lib.fc_clear_ref_photo.restype = c_int

    lib.fc_analyze_ref_photo.argtypes = [
        c_void_p,
        POINTER(c_char),
        c_size_t,
        POINTER(c_size_t),
    ]
    lib.fc_analyze_ref_photo.restype = c_int

    lib.fc_estimate_key_from_pins.argtypes = [
        c_void_p,
        c_float,
        c_float,
        c_float,
        c_float,
        c_bool,
        POINTER(c_float),
        POINTER(c_float),
    ]
    lib.fc_estimate_key_from_pins.restype = c_int

    lib.fc_load_slot_mesh_bytes.argtypes = [
        c_void_p,
        c_uint32,
        c_char_p,
        POINTER(c_uint8),
        c_size_t,
        c_char_p,
    ]
    lib.fc_load_slot_mesh_bytes.restype = c_int

    lib.fc_load_slot_builtin_asset.argtypes = [c_void_p, c_uint32, c_char_p]
    lib.fc_load_slot_builtin_asset.restype = c_int

    lib.fc_clear_slot.argtypes = [c_void_p, c_uint32]
    lib.fc_clear_slot.restype = c_int

    lib.fc_set_slot_transform.argtypes = [
        c_void_p,
        c_uint32,
        c_float,
        c_float,
        c_float,
        c_float,
        c_float,
        c_float,
        c_float,
    ]
    lib.fc_set_slot_transform.restype = c_int

    lib.fc_set_slot_socket.argtypes = [c_void_p, c_uint32, c_uint32, c_int32]
    lib.fc_set_slot_socket.restype = c_int

    lib.fc_set_active_slot.argtypes = [c_void_p, c_uint32]
    lib.fc_set_active_slot.restype = c_int

    lib.fc_set_transform_mode.argtypes = [c_void_p, c_uint32]
    lib.fc_set_transform_mode.restype = c_int

    lib.fc_pick_scene_slot.argtypes = [
        c_void_p,
        c_float,
        c_float,
        c_float,
        c_float,
        POINTER(c_int32),
    ]
    lib.fc_pick_scene_slot.restype = c_int

    lib.fc_transform_drag_begin.argtypes = [
        c_void_p,
        c_float,
        c_float,
        c_float,
        c_float,
        POINTER(c_int32),
    ]
    lib.fc_transform_drag_begin.restype = c_int

    lib.fc_transform_drag_move.argtypes = [
        c_void_p,
        c_float,
        c_float,
        c_float,
        c_float,
        c_bool,
        POINTER(c_bool),
    ]
    lib.fc_transform_drag_move.restype = c_int

    lib.fc_transform_drag_end.argtypes = [c_void_p, POINTER(c_bool)]
    lib.fc_transform_drag_end.restype = c_int

    lib.fc_set_hand_pose_json.argtypes = [c_void_p, c_char_p, c_size_t]
    lib.fc_set_hand_pose_json.restype = c_int

    lib.fc_get_hand_pose_json.argtypes = [
        c_void_p,
        POINTER(c_char),
        c_size_t,
        POINTER(c_size_t),
    ]
    lib.fc_get_hand_pose_json.restype = c_int

    lib.fc_apply_hand_preset.argtypes = [c_void_p, c_char_p]
    lib.fc_apply_hand_preset.restype = c_int

    lib.fc_hand_finger_drag.argtypes = [c_void_p, c_uint32, c_float, c_bool]
    lib.fc_hand_finger_drag.restype = c_int

    lib.fc_save_custom_hand_pose.argtypes = [
        c_void_p,
        c_char_p,
        POINTER(c_char),
        c_size_t,
    ]
    lib.fc_save_custom_hand_pose.restype = c_int

    lib.fc_list_custom_hand_poses_json.argtypes = [
        c_void_p,
        POINTER(c_char),
        c_size_t,
        POINTER(c_size_t),
    ]
    lib.fc_list_custom_hand_poses_json.restype = c_int

    lib.fc_delete_custom_hand_pose.argtypes = [c_void_p, c_char_p]
    lib.fc_delete_custom_hand_pose.restype = c_int


_DLL_DIR_HANDLES: list[object] = []
_DLL_DIR_PATHS: set[str] = set()


def load_formcore_library(dll_path: Path | None = None) -> ctypes.CDLL:
    """Loads `formcore.dll` safely via `os.add_dll_directory` on Windows Python 3.8+."""
    plugin_dir = Path(__file__).resolve().parent
    candidate = dll_path.resolve() if dll_path is not None else None
    if candidate is None:
        local_dll = plugin_dir / "formcore.dll"
        if local_dll.is_file():
            candidate = local_dll.resolve()
        else:
            repo_dll = plugin_dir.parent.parent / "target" / "release" / "formcore.dll"
            candidate = (repo_dll if repo_dll.is_file() else local_dll).resolve()

    if sys.platform == "win32" and hasattr(os, "add_dll_directory"):
        parent_str = os.path.abspath(str(candidate.parent))
        if parent_str not in _DLL_DIR_PATHS:
            _DLL_DIR_HANDLES.append(os.add_dll_directory(parent_str))
            _DLL_DIR_PATHS.add(parent_str)

    lib = ctypes.CDLL(str(candidate))
    _bind_library(lib)
    abi = lib.fc_version_abi()
    if abi != FC_ABI_VERSION:
        raise FormCoreError(
            FcStatus.ERR_UNSUPPORTED,
            f"ABI mismatch: expected {FC_ABI_VERSION}, got {abi}",
        )
    return lib


class FormCoreBridge:
    """Safe Python wrapper around an offscreen `FcContext*` handle."""

    def __init__(
        self,
        width_px: int = 320,
        height_px: int = 420,
        dpr: float = 1.0,
        data_dir: Path | None = None,
        dll_path: Path | None = None,
    ) -> None:
        self._lib = load_formcore_library(dll_path)
        self._ctx = c_void_p(None)
        w = max(1, int(width_px))
        h = max(1, int(height_px))
        self._poll_buf = (c_uint8 * max(w * h * 4, 4))()
        dir_bytes = str(data_dir).encode("utf-8") if data_dir is not None else None
        status = self._lib.fc_create_offscreen(
            w,
            h,
            float(dpr),
            dir_bytes,
            ctypes.byref(self._ctx),
        )
        if status != FcStatus.OK or not self._ctx.value:
            raise FormCoreError(status, "fc_create_offscreen failed")

    def __del__(self) -> None:
        if getattr(self, "_ctx", None) is not None:
            try:
                self.close()
            except Exception:
                pass

    def close(self) -> None:
        if self._ctx.value:
            self._lib.fc_destroy(self._ctx)
            self._ctx = c_void_p(None)

    def __enter__(self) -> FormCoreBridge:
        return self

    def __exit__(self, *_exc: object) -> None:
        self.close()

    def _last_error(self) -> str:
        if not self._ctx.value:
            return "context closed"
        buf = create_string_buffer(1024)
        self._lib.fc_last_error_message(self._ctx, buf, len(buf))
        return buf.value.decode("utf-8", errors="replace")

    def _check(self, status: int) -> None:
        if status != FcStatus.OK:
            raise FormCoreError(status, self._last_error())

    def resize(self, width_px: int, height_px: int, dpr: float = 1.0) -> None:
        self._check(self._lib.fc_resize(self._ctx, int(width_px), int(height_px), float(dpr)))

    def request_render(self) -> None:
        self._check(self._lib.fc_request_render(self._ctx))

    def set_viewport_transparent(self, transparent: bool) -> None:
        self._check(self._lib.fc_set_viewport_transparent(self._ctx, bool(transparent)))

    def poll_frame_zero_copy(self) -> tuple[int, int, int, int, memoryview] | None:
        """Polls mailbox and returns `(frame_seq, w, h, stride, memoryview)` without copying bytes."""
        if not self._ctx.value:
            return None
        info = FcFrameInfo()
        status = FcStatus.ERR_BUFFER_TOO_SMALL
        for _ in range(3):
            status = self._lib.fc_poll_frame_rgba8(
                self._ctx,
                self._poll_buf,
                len(self._poll_buf),
                ctypes.byref(info),
            )
            if status != FcStatus.ERR_BUFFER_TOO_SMALL:
                break
            needed = max(int(info.stride_bytes) * int(info.height_px), 4)
            self._poll_buf = (c_uint8 * needed)()
        self._check(status)
        if not info.has_new_frame:
            return None
        needed = int(info.stride_bytes) * int(info.height_px)
        if needed < 0 or needed > len(self._poll_buf):
            raise FormCoreError(
                FcStatus.ERR_BUFFER_TOO_SMALL,
                f"frame payload {needed} exceeds buffer {len(self._poll_buf)}",
            )
        return (
            int(info.frame_seq),
            int(info.width_px),
            int(info.height_px),
            int(info.stride_bytes),
            memoryview(self._poll_buf)[:needed],
        )

    def poll_frame_rgba8(self) -> PolledFrame | None:
        if not self._ctx.value:
            return None
        info = FcFrameInfo()
        status = FcStatus.ERR_BUFFER_TOO_SMALL
        for _ in range(3):
            status = self._lib.fc_poll_frame_rgba8(
                self._ctx,
                self._poll_buf,
                len(self._poll_buf),
                ctypes.byref(info),
            )
            if status != FcStatus.ERR_BUFFER_TOO_SMALL:
                break
            needed = max(int(info.stride_bytes) * int(info.height_px), 4)
            self._poll_buf = (c_uint8 * needed)()
        self._check(status)
        if not info.has_new_frame:
            return None
        needed = int(info.stride_bytes) * int(info.height_px)
        if needed < 0 or needed > len(self._poll_buf):
            raise FormCoreError(
                FcStatus.ERR_BUFFER_TOO_SMALL,
                f"frame payload {needed} exceeds buffer {len(self._poll_buf)}",
            )
        return PolledFrame(
            frame_seq=int(info.frame_seq),
            width=int(info.width_px),
            height=int(info.height_px),
            stride_bytes=int(info.stride_bytes),
            tier_level=int(info.tier_level),
            rgba8=bytes(memoryview(self._poll_buf)[:needed]),
        )

    def render_snapshot_png(
        self, width_px: int, height_px: int, transparent_bg: bool = True
    ) -> bytes:
        png_ptr = POINTER(c_uint8)()
        png_len = c_size_t(0)
        self._check(
            self._lib.fc_render_png_rgba(
                self._ctx,
                int(width_px),
                int(height_px),
                bool(transparent_bg),
                ctypes.byref(png_ptr),
                ctypes.byref(png_len),
            )
        )
        try:
            return ctypes.string_at(png_ptr, int(png_len.value))
        finally:
            self._lib.fc_free_bytes(png_ptr, png_len.value)

    def snapshot_png_begin(
        self, width_px: int, height_px: int, transparent_bg: bool = True
    ) -> int:
        job_id = c_uint64(0)
        self._check(
            self._lib.fc_snapshot_png_begin(
                self._ctx,
                int(width_px),
                int(height_px),
                bool(transparent_bg),
                ctypes.byref(job_id),
            )
        )
        return int(job_id.value)

    def snapshot_png_poll(self, job_id: int) -> bytes | None:
        ready = c_bool(False)
        png_ptr = POINTER(c_uint8)()
        png_len = c_size_t(0)
        self._check(
            self._lib.fc_snapshot_png_poll(
                self._ctx,
                int(job_id),
                ctypes.byref(ready),
                ctypes.byref(png_ptr),
                ctypes.byref(png_len),
            )
        )
        if not ready.value:
            return None
        try:
            return ctypes.string_at(png_ptr, int(png_len.value))
        finally:
            self._lib.fc_free_bytes(png_ptr, png_len.value)

    def pick_pixel(self, x_px: int, y_px: int) -> PickedPixel:
        out = FcPickedPixel()
        self._check(self._lib.fc_pick_pixel(self._ctx, int(x_px), int(y_px), ctypes.byref(out)))
        return PickedPixel(
            r=int(out.r),
            g=int(out.g),
            b=int(out.b),
            a=int(out.a),
            oklab_l_pct=float(out.oklab_l_pct),
            h_deg=float(out.h_deg),
            s_pct=float(out.s_pct),
            l_pct=float(out.l_pct),
            hex=bytes(out.hex).split(b"\x00", 1)[0].decode("ascii", errors="replace"),
            valid=bool(out.valid),
        )

    def begin_gesture(self) -> None:
        self._check(self._lib.fc_begin_gesture(self._ctx))

    def commit_gesture(self) -> None:
        self._check(self._lib.fc_commit_gesture(self._ctx))

    def undo(self) -> bool:
        changed = c_bool(False)
        self._check(self._lib.fc_undo(self._ctx, ctypes.byref(changed)))
        return bool(changed.value)

    def redo(self) -> bool:
        changed = c_bool(False)
        self._check(self._lib.fc_redo(self._ctx, ctypes.byref(changed)))
        return bool(changed.value)

    def camera_slot_save(self, slot_idx: int) -> None:
        self._check(self._lib.fc_camera_slot_save(self._ctx, int(slot_idx)))

    def camera_slot_recall(self, slot_idx: int) -> bool:
        recalled = c_bool(False)
        self._check(
            self._lib.fc_camera_slot_recall(self._ctx, int(slot_idx), ctypes.byref(recalled))
        )
        return bool(recalled.value)

    def camera_orbit(self, delta_yaw_rad: float, delta_pitch_rad: float) -> None:
        self._check(
            self._lib.fc_camera_orbit(self._ctx, float(delta_yaw_rad), float(delta_pitch_rad))
        )

    def camera_zoom(self, delta_zoom: float) -> None:
        self._check(self._lib.fc_camera_zoom(self._ctx, float(delta_zoom)))

    def camera_pan(self, delta_x: float, delta_y: float) -> None:
        self._check(self._lib.fc_camera_pan(self._ctx, float(delta_x), float(delta_y)))

    def camera_reset(self) -> None:
        self._check(self._lib.fc_camera_reset(self._ctx))

    def set_light_spherical(
        self, light_idx: int, azimuth_deg: float, elevation_deg: float, intensity: float
    ) -> None:
        self._check(
            self._lib.fc_set_light_spherical(
                self._ctx,
                int(light_idx),
                float(azimuth_deg),
                float(elevation_deg),
                float(intensity),
            )
        )

    def set_param_f32(self, param_id: int, value: float) -> None:
        self._check(self._lib.fc_set_param_f32(self._ctx, int(param_id), float(value)))

    def set_param_u32(self, param_id: int, value: int) -> None:
        self._check(self._lib.fc_set_param_u32(self._ctx, int(param_id), int(value)))

    def set_rig_bone_euler(
        self, region: int, yaw_deg: float, pitch_deg: float, roll_deg: float
    ) -> None:
        self._check(
            self._lib.fc_set_rig_bone_euler(
                self._ctx, int(region), float(yaw_deg), float(pitch_deg), float(roll_deg)
            )
        )

    def set_color_hex(self, color_slot: int, hex_str: str) -> None:
        self._check(self._lib.fc_set_color_hex(self._ctx, int(color_slot), hex_str.encode("utf-8")))

    def apply_state(self, state: dict[str, Any]) -> None:
        raw = json.dumps(state).encode("utf-8")
        self._check(self._lib.fc_apply_state_json(self._ctx, raw, len(raw)))

    def export_state(self) -> dict[str, Any]:
        cap = 16_384
        for _ in range(3):
            buf = create_string_buffer(cap)
            written = c_size_t(0)
            status = self._lib.fc_export_state_json(
                self._ctx, buf, cap, ctypes.byref(written)
            )
            if status == FcStatus.ERR_BUFFER_TOO_SMALL:
                cap = max(cap * 2, int(written.value) + 16)
                continue
            self._check(status)
            return json.loads(buf.value.decode("utf-8"))
        raise FormCoreError(FcStatus.ERR_BUFFER_TOO_SMALL, "state JSON exceeded retry buffer")

    def load_asset_by_id(self, asset_id: str) -> None:
        self._check(self._lib.fc_load_asset_by_id(self._ctx, asset_id.encode("utf-8")))

    def import_asset_file(self, path: Path) -> str:
        out_buf = create_string_buffer(256)
        self._check(
            self._lib.fc_import_asset_file(
                self._ctx, str(path).encode("utf-8"), out_buf, len(out_buf)
            )
        )
        return out_buf.value.decode("utf-8")

    def sample_canvas_rgba(
        self, rgba8: bytes, width: int, height: int, auto_apply: bool = True
    ) -> CanvasSampleSwatches:
        w, h = int(width), int(height)
        if w <= 0 or h <= 0:
            raise ValueError("width and height must be > 0")
        expected = w * h * 4
        if len(rgba8) < expected:
            raise ValueError(f"rgba8 length {len(rgba8)} < expected {expected}")
        arr = (c_uint8 * expected).from_buffer_copy(rgba8[:expected])
        sample = FcCanvasSample()
        self._check(
            self._lib.fc_sample_canvas_rgba(
                self._ctx,
                arr,
                w,
                h,
                bool(auto_apply),
                ctypes.byref(sample),
            )
        )
        return CanvasSampleSwatches(
            key_rgba=tuple(int(sample.key_rgba[i]) for i in range(4)),  # type: ignore[arg-type]
            mid_rgba=tuple(int(sample.mid_rgba[i]) for i in range(4)),  # type: ignore[arg-type]
            shadow_rgba=tuple(int(sample.shadow_rgba[i]) for i in range(4)),  # type: ignore[arg-type]
            estimated_kelvin=int(sample.estimated_kelvin),
            applied_to_rig=bool(sample.applied_to_rig),
        )

    def sample_canvas_preview(
        self, rgba8: bytes, width: int, height: int
    ) -> CanvasSampleSwatches:
        w, h = int(width), int(height)
        if w <= 0 or h <= 0:
            raise ValueError("width and height must be > 0")
        expected = w * h * 4
        if len(rgba8) < expected:
            raise ValueError(f"rgba8 length {len(rgba8)} < expected {expected}")
        arr = (c_uint8 * expected).from_buffer_copy(rgba8[:expected])
        sample = FcCanvasSample()
        self._check(
            self._lib.fc_sample_canvas_preview(
                self._ctx, arr, w, h, ctypes.byref(sample)
            )
        )
        return CanvasSampleSwatches(
            key_rgba=tuple(int(sample.key_rgba[i]) for i in range(4)),  # type: ignore[arg-type]
            mid_rgba=tuple(int(sample.mid_rgba[i]) for i in range(4)),  # type: ignore[arg-type]
            shadow_rgba=tuple(int(sample.shadow_rgba[i]) for i in range(4)),  # type: ignore[arg-type]
            estimated_kelvin=int(sample.estimated_kelvin),
            applied_to_rig=bool(sample.applied_to_rig),
        )

    def sample_canvas_apply(self) -> None:
        self._check(self._lib.fc_sample_canvas_apply(self._ctx))

    def sample_canvas_undo(self) -> None:
        self._check(self._lib.fc_sample_canvas_undo(self._ctx))

    def gizmo_pointer_move(
        self,
        x_logical: float,
        y_logical: float,
        view_w: float,
        view_h: float,
        shift_held: bool = False,
        alt_held: bool = False,
        ctrl_held: bool = False,
    ) -> bool:
        redraw = c_bool(False)
        self._check(
            self._lib.fc_gizmo_pointer_move(
                self._ctx,
                float(x_logical),
                float(y_logical),
                float(view_w),
                float(view_h),
                bool(shift_held),
                bool(alt_held),
                bool(ctrl_held),
                ctypes.byref(redraw),
            )
        )
        return bool(redraw.value)

    def gizmo_pointer_down(
        self,
        x_logical: float,
        y_logical: float,
        view_w: float,
        view_h: float,
        button: int = 0,
        shift_held: bool = False,
        alt_held: bool = False,
        ctrl_held: bool = False,
    ) -> int:
        hit = c_int32(-1)
        self._check(
            self._lib.fc_gizmo_pointer_down(
                self._ctx,
                float(x_logical),
                float(y_logical),
                float(view_w),
                float(view_h),
                int(button),
                bool(shift_held),
                bool(alt_held),
                bool(ctrl_held),
                ctypes.byref(hit),
            )
        )
        return int(hit.value)

    def gizmo_pointer_up(self) -> None:
        self._check(self._lib.fc_gizmo_pointer_up(self._ctx))

    def gizmo_pointer_leave(self) -> None:
        self._check(self._lib.fc_gizmo_pointer_leave(self._ctx))

    def gizmo_scroll_intensity(self, delta_steps: float) -> None:
        self._check(self._lib.fc_gizmo_scroll_intensity(self._ctx, float(delta_steps)))

    def gizmo_place_highlight(
        self, x_logical: float, y_logical: float, view_w: float, view_h: float
    ) -> bool:
        hit = c_bool(False)
        self._check(
            self._lib.fc_gizmo_place_highlight(
                self._ctx,
                float(x_logical),
                float(y_logical),
                float(view_w),
                float(view_h),
                ctypes.byref(hit),
            )
        )
        return bool(hit.value)

    def gizmo_tick_fade(self, dt_ms: float) -> bool:
        animating = c_bool(False)
        self._check(
            self._lib.fc_gizmo_tick_fade(self._ctx, float(dt_ms), ctypes.byref(animating))
        )
        return bool(animating.value)

    def gizmo_get_hover_info(self, view_w: float, view_h: float) -> GizmoHoverInfo:
        out = FcGizmoHoverInfo()
        self._check(
            self._lib.fc_gizmo_get_hover_info(
                self._ctx, float(view_w), float(view_h), ctypes.byref(out)
            )
        )
        return GizmoHoverInfo(
            hovered_light_idx=int(out.hovered_light_idx),
            selected_light_idx=int(out.selected_light_idx),
            dragging_light_idx=int(out.dragging_light_idx),
            kind=int(out.kind),
            kelvin=int(out.kelvin),
            intensity_pct=int(out.intensity_pct),
            screen_x=float(out.screen_x),
            screen_y=float(out.screen_y),
            occluded=bool(out.occluded),
            visible=bool(out.visible),
        )

    def gizmo_toggle_solo(self, light_idx: int) -> None:
        self._check(self._lib.fc_gizmo_toggle_solo(self._ctx, int(light_idx)))

    def gizmo_toggle_mute(self, light_idx: int) -> None:
        self._check(self._lib.fc_gizmo_toggle_mute(self._ctx, int(light_idx)))

    def gizmo_set_kind(self, light_idx: int, kind: int) -> None:
        self._check(self._lib.fc_gizmo_set_kind(self._ctx, int(light_idx), int(kind)))

    def list_presets(self) -> list[dict[str, Any]]:
        cap = 32_768
        for _ in range(3):
            buf = create_string_buffer(cap)
            written = c_size_t(0)
            status = self._lib.fc_preset_list_json(
                self._ctx, buf, cap, ctypes.byref(written)
            )
            if status == FcStatus.ERR_BUFFER_TOO_SMALL:
                cap = max(cap * 2, int(written.value) + 16)
                continue
            self._check(status)
            return json.loads(buf.value.decode("utf-8"))
        raise FormCoreError(FcStatus.ERR_BUFFER_TOO_SMALL, "preset list JSON exceeded retry buffer")

    def save_preset_atomic(self, name: str, category: str = "custom") -> str:
        out_id = create_string_buffer(64)
        self._check(
            self._lib.fc_preset_save_atomic(
                self._ctx,
                name.encode("utf-8"),
                category.encode("utf-8"),
                out_id,
                len(out_id),
            )
        )
        return out_id.value.decode("utf-8")

    def load_preset(self, preset_id: str) -> None:
        self._check(self._lib.fc_preset_load(self._ctx, preset_id.encode("utf-8")))

    def delete_preset(self, preset_id: str) -> None:
        self._check(self._lib.fc_preset_delete(self._ctx, preset_id.encode("utf-8")))

    def session_sync_read(self) -> bool:
        applied = c_bool(False)
        self._check(self._lib.fc_session_sync_read(self._ctx, ctypes.byref(applied)))
        return bool(applied.value)

    def session_sync_write(self) -> None:
        self._check(self._lib.fc_session_sync_write(self._ctx))

    def load_gobo_png(self, png_bytes: bytes, asset_id: str | None = None) -> None:
        if not png_bytes:
            raise ValueError("png_bytes cannot be empty")
        arr = (c_uint8 * len(png_bytes)).from_buffer_copy(png_bytes)
        aid = asset_id.encode("utf-8") if asset_id else None
        self._check(self._lib.fc_load_gobo_png(self._ctx, arr, len(png_bytes), aid))

    def clear_gobo_png(self) -> None:
        self._check(self._lib.fc_clear_gobo_png(self._ctx))

    def load_matcap_png(self, png_bytes: bytes, asset_id: str | None = None) -> None:
        if not png_bytes:
            raise ValueError("png_bytes cannot be empty")
        arr = (c_uint8 * len(png_bytes)).from_buffer_copy(png_bytes)
        aid = asset_id.encode("utf-8") if asset_id else None
        self._check(self._lib.fc_load_matcap_png(self._ctx, arr, len(png_bytes), aid))

    def clear_matcap_png(self) -> None:
        self._check(self._lib.fc_clear_matcap_png(self._ctx))

    def render_contact_sheet_png(
        self, tile_width_px: int, tile_height_px: int, transparent_bg: bool = True
    ) -> bytes:
        png_ptr = POINTER(c_uint8)()
        png_len = c_size_t(0)
        self._check(
            self._lib.fc_render_contact_sheet_png(
                self._ctx,
                int(tile_width_px),
                int(tile_height_px),
                bool(transparent_bg),
                ctypes.byref(png_ptr),
                ctypes.byref(png_len),
            )
        )
        try:
            return ctypes.string_at(png_ptr, int(png_len.value))
        finally:
            self._lib.fc_free_bytes(png_ptr, png_len.value)

    def render_contact_sheet_rgba(
        self, tile_width_px: int, tile_height_px: int, transparent_bg: bool = True
    ) -> tuple[int, int, bytes]:
        rgba_ptr = POINTER(c_uint8)()
        rgba_len = c_size_t(0)
        total_w = c_uint32(0)
        total_h = c_uint32(0)
        self._check(
            self._lib.fc_render_contact_sheet_rgba(
                self._ctx,
                int(tile_width_px),
                int(tile_height_px),
                bool(transparent_bg),
                ctypes.byref(rgba_ptr),
                ctypes.byref(rgba_len),
                ctypes.byref(total_w),
                ctypes.byref(total_h),
            )
        )
        try:
            return (
                int(total_w.value),
                int(total_h.value),
                ctypes.string_at(rgba_ptr, int(rgba_len.value)),
            )
        finally:
            self._lib.fc_free_bytes(rgba_ptr, rgba_len.value)

    def export_png_with_state(
        self, width_px: int, height_px: int, transparent_bg: bool = True
    ) -> bytes:
        png_ptr = POINTER(c_uint8)()
        png_len = c_size_t(0)
        self._check(
            self._lib.fc_export_png_with_state(
                self._ctx,
                int(width_px),
                int(height_px),
                bool(transparent_bg),
                ctypes.byref(png_ptr),
                ctypes.byref(png_len),
            )
        )
        try:
            return ctypes.string_at(png_ptr, int(png_len.value))
        finally:
            self._lib.fc_free_bytes(png_ptr, png_len.value)

    def parse_png_state(self, png_bytes: bytes) -> dict[str, Any] | None:
        if not png_bytes:
            return None
        arr = (c_uint8 * len(png_bytes)).from_buffer_copy(png_bytes)
        cap = 32_768
        for _ in range(3):
            buf = create_string_buffer(cap)
            written = c_size_t(0)
            found = c_bool(False)
            status = self._lib.fc_parse_png_state_json(
                self._ctx,
                arr,
                len(png_bytes),
                buf,
                cap,
                ctypes.byref(written),
                ctypes.byref(found),
            )
            if status == FcStatus.ERR_BUFFER_TOO_SMALL:
                cap = max(cap * 2, int(written.value) + 16)
                continue
            self._check(status)
            if not found.value:
                return None
            return json.loads(buf.value.decode("utf-8"))
        raise FormCoreError(FcStatus.ERR_BUFFER_TOO_SMALL, "parsed PNG state JSON exceeded buffer")

    def load_ref_photo_png(self, png_bytes: bytes) -> None:
        if not png_bytes:
            raise ValueError("png_bytes cannot be empty")
        arr = (c_uint8 * len(png_bytes)).from_buffer_copy(png_bytes)
        self._check(self._lib.fc_load_ref_photo_png(self._ctx, arr, len(png_bytes)))

    def load_ref_photo_rgba(self, rgba8: bytes, width: int, height: int) -> None:
        w, h = int(width), int(height)
        if w <= 0 or h <= 0:
            raise ValueError("width and height must be > 0")
        expected = w * h * 4
        if len(rgba8) < expected:
            raise ValueError(f"rgba8 length {len(rgba8)} < expected {expected}")
        arr = (c_uint8 * expected).from_buffer_copy(rgba8[:expected])
        self._check(self._lib.fc_load_ref_photo_rgba(self._ctx, arr, w, h))

    def clear_ref_photo(self) -> None:
        self._check(self._lib.fc_clear_ref_photo(self._ctx))

    def analyze_ref_photo(self) -> dict[str, Any]:
        cap = 4096
        for _ in range(3):
            buf = create_string_buffer(cap)
            written = c_size_t(0)
            status = self._lib.fc_analyze_ref_photo(
                self._ctx, buf, cap, ctypes.byref(written)
            )
            if status == FcStatus.ERR_BUFFER_TOO_SMALL:
                cap = max(cap * 2, int(written.value) + 16)
                continue
            self._check(status)
            return json.loads(buf.value.decode("utf-8"))
        raise FormCoreError(FcStatus.ERR_BUFFER_TOO_SMALL, "ref analysis JSON exceeded buffer")

    def estimate_key_from_pins(
        self,
        highlight_u: float,
        highlight_v: float,
        shadow_u: float,
        shadow_v: float,
        is_rim: bool = False,
    ) -> tuple[float, float]:
        out_az = c_float(0.0)
        out_el = c_float(0.0)
        self._check(
            self._lib.fc_estimate_key_from_pins(
                self._ctx,
                float(highlight_u),
                float(highlight_v),
                float(shadow_u),
                float(shadow_v),
                bool(is_rim),
                ctypes.byref(out_az),
                ctypes.byref(out_el),
            )
        )
        return (float(out_az.value), float(out_el.value))

    def load_slot_mesh_bytes(
        self, slot_idx: int, ext: str, raw_bytes: bytes, asset_id: str | None = None
    ) -> None:
        if not raw_bytes:
            raise ValueError("raw_bytes cannot be empty")
        arr = (c_uint8 * len(raw_bytes)).from_buffer_copy(raw_bytes)
        aid = asset_id.encode("utf-8") if asset_id else None
        self._check(
            self._lib.fc_load_slot_mesh_bytes(
                self._ctx,
                int(slot_idx),
                ext.encode("utf-8"),
                arr,
                len(raw_bytes),
                aid,
            )
        )

    def load_slot_builtin_asset(self, slot_idx: int, asset_id: str) -> None:
        self._check(
            self._lib.fc_load_slot_builtin_asset(
                self._ctx, int(slot_idx), asset_id.encode("utf-8")
            )
        )

    def clear_slot(self, slot_idx: int) -> None:
        self._check(self._lib.fc_clear_slot(self._ctx, int(slot_idx)))

    def set_slot_transform(
        self,
        slot_idx: int,
        position: tuple[float, float, float] = (0.0, 0.0, 0.0),
        rotation_deg: tuple[float, float, float] = (0.0, 0.0, 0.0),
        scale: float = 1.0,
    ) -> None:
        self._check(
            self._lib.fc_set_slot_transform(
                self._ctx,
                int(slot_idx),
                float(position[0]),
                float(position[1]),
                float(position[2]),
                float(rotation_deg[0]),
                float(rotation_deg[1]),
                float(rotation_deg[2]),
                float(scale),
            )
        )

    def set_slot_socket(
        self, slot_idx: int, socket_kind: int, host_slot_idx: int = -1
    ) -> None:
        self._check(
            self._lib.fc_set_slot_socket(
                self._ctx, int(slot_idx), int(socket_kind), int(host_slot_idx)
            )
        )

    def set_active_slot(self, slot_idx: int) -> None:
        self._check(self._lib.fc_set_active_slot(self._ctx, int(slot_idx)))

    def set_transform_mode(self, mode: int) -> None:
        self._check(self._lib.fc_set_transform_mode(self._ctx, int(mode)))

    def pick_scene_slot(
        self, x_logical: float, y_logical: float, view_w: float, view_h: float
    ) -> int:
        out_slot = c_int32(-1)
        self._check(
            self._lib.fc_pick_scene_slot(
                self._ctx,
                float(x_logical),
                float(y_logical),
                float(view_w),
                float(view_h),
                ctypes.byref(out_slot),
            )
        )
        return int(out_slot.value)

    def transform_drag_begin(
        self, x_logical: float, y_logical: float, view_w: float, view_h: float
    ) -> int:
        out_axis = c_int32(-1)
        self._check(
            self._lib.fc_transform_drag_begin(
                self._ctx,
                float(x_logical),
                float(y_logical),
                float(view_w),
                float(view_h),
                ctypes.byref(out_axis),
            )
        )
        return int(out_axis.value)

    def transform_drag_move(
        self,
        x_logical: float,
        y_logical: float,
        view_w: float,
        view_h: float,
        shift_held: bool = False,
    ) -> bool:
        out_changed = c_bool(False)
        self._check(
            self._lib.fc_transform_drag_move(
                self._ctx,
                float(x_logical),
                float(y_logical),
                float(view_w),
                float(view_h),
                bool(shift_held),
                ctypes.byref(out_changed),
            )
        )
        return bool(out_changed.value)

    def transform_drag_end(self) -> bool:
        out_committed = c_bool(False)
        self._check(
            self._lib.fc_transform_drag_end(self._ctx, ctypes.byref(out_committed))
        )
        return bool(out_committed.value)

    def set_hand_pose(self, pose: dict[str, Any]) -> None:
        raw = json.dumps(pose).encode("utf-8")
        self._check(self._lib.fc_set_hand_pose_json(self._ctx, raw, len(raw)))

    def get_hand_pose(self) -> dict[str, Any]:
        cap = 8192
        for _ in range(3):
            buf = create_string_buffer(cap)
            written = c_size_t(0)
            status = self._lib.fc_get_hand_pose_json(
                self._ctx, buf, cap, ctypes.byref(written)
            )
            if status == FcStatus.ERR_BUFFER_TOO_SMALL:
                cap = max(cap * 2, int(written.value) + 16)
                continue
            self._check(status)
            return json.loads(buf.value.decode("utf-8"))
        raise FormCoreError(FcStatus.ERR_BUFFER_TOO_SMALL, "hand pose JSON exceeded buffer")

    def apply_hand_preset(self, preset_id: str) -> None:
        self._check(
            self._lib.fc_apply_hand_preset(self._ctx, preset_id.encode("utf-8"))
        )

    def hand_finger_drag(
        self, finger_idx: int, delta_y: float, shift_held: bool = False
    ) -> None:
        self._check(
            self._lib.fc_hand_finger_drag(
                self._ctx, int(finger_idx), float(delta_y), bool(shift_held)
            )
        )

    def save_custom_hand_pose(self, name: str) -> str:
        out_id = create_string_buffer(64)
        self._check(
            self._lib.fc_save_custom_hand_pose(
                self._ctx, name.encode("utf-8"), out_id, len(out_id)
            )
        )
        return out_id.value.decode("utf-8")

    def list_custom_hand_poses(self) -> list[dict[str, Any]]:
        cap = 32_768
        for _ in range(3):
            buf = create_string_buffer(cap)
            written = c_size_t(0)
            status = self._lib.fc_list_custom_hand_poses_json(
                self._ctx, buf, cap, ctypes.byref(written)
            )
            if status == FcStatus.ERR_BUFFER_TOO_SMALL:
                cap = max(cap * 2, int(written.value) + 16)
                continue
            self._check(status)
            return json.loads(buf.value.decode("utf-8"))
        raise FormCoreError(FcStatus.ERR_BUFFER_TOO_SMALL, "custom hand poses JSON exceeded buffer")

    def delete_custom_hand_pose(self, pose_id: str) -> None:
        self._check(
            self._lib.fc_delete_custom_hand_pose(self._ctx, pose_id.encode("utf-8"))
        )
