"""Headless ctypes parity & formcore.dll smoke test for Krita plugin."""

from __future__ import annotations

import os
import re
import sys
import tempfile
import time
from pathlib import Path

PLUGIN_DIR = Path(__file__).resolve().parents[1]
REPO_ROOT = PLUGIN_DIR.parents[1]
sys.path.insert(0, str(PLUGIN_DIR))

from ffi_bridge import (  # noqa: E402
    ALL_CONTRACT_SYMBOLS,
    FC_ABI_VERSION,
    FcParamId,
    FormCoreBridge,
    load_formcore_library,
)


def test_header_symbol_parity() -> None:
    header = (REPO_ROOT / "contracts" / "formcore.h").read_text(encoding="utf-8")
    declared = set(re.findall(r"\bfc_[a-z0-9_]+\b(?=\s*\()", header))
    assert declared == set(ALL_CONTRACT_SYMBOLS), (
        f"Header vs ffi_bridge mismatch: missing={declared - set(ALL_CONTRACT_SYMBOLS)}, "
        f"extra={set(ALL_CONTRACT_SYMBOLS) - declared}"
    )

    dll = REPO_ROOT / "target" / "release" / "formcore.dll"
    lib = load_formcore_library(dll)
    assert lib.fc_version_abi() == FC_ABI_VERSION
    for sym in ALL_CONTRACT_SYMBOLS:
        assert hasattr(lib, sym), f"formcore.dll missing exported symbol {sym}"


def test_headless_347x513_and_wave2_ergonomics() -> None:
    dll = REPO_ROOT / "target" / "release" / "formcore.dll"
    with tempfile.TemporaryDirectory(prefix="heliodon_krita_smoke_") as tmp_dir:
        with FormCoreBridge(
            width_px=347,
            height_px=513,
            dpr=1.25,
            data_dir=Path(tmp_dir),
            dll_path=dll,
        ) as bridge:
            deadline = time.monotonic() + 10.0
            frame = None
            while time.monotonic() < deadline:
                frame = bridge.poll_frame_rgba8()
                if frame is not None:
                    break
                time.sleep(0.01)

            assert frame is not None, "Timed out waiting for 347x513 mailbox frame"
            assert frame.width == 347
            assert frame.height == 513
            assert frame.stride_bytes == 347 * 4
            assert len(frame.rgba8) == 347 * 513 * 4

            # Non-blocking async PNG snapshot begin/poll
            job_id = bridge.snapshot_png_begin(192, 192, transparent_bg=True)
            png_bytes = None
            snap_deadline = time.monotonic() + 10.0
            while time.monotonic() < snap_deadline:
                png_bytes = bridge.snapshot_png_poll(job_id)
                if png_bytes is not None:
                    break
                time.sleep(0.01)
            assert png_bytes is not None, "Timed out waiting for async PNG snapshot"
            assert png_bytes[:8] == b"\x89PNG\r\n\x1a\n", "Invalid PNG signature"
            assert len(png_bytes) > 64

            # Live pixel eyedropper
            px = bridge.pick_pixel(173, 256)
            assert px.valid and px.hex.startswith("#")

            # White-paper-resilient sample_canvas preview -> apply -> undo
            rgba_sample = bytearray()
            for i in range(64 * 64):
                rgba_sample.extend((230, 140, 80, 255) if i % 5 == 0 else (252, 252, 252, 255))
            preview = bridge.sample_canvas_preview(bytes(rgba_sample), 64, 64)
            assert not preview.applied_to_rig
            bridge.sample_canvas_apply()
            bridge.sample_canvas_undo()

            # Camera slot, undo/redo & diegetic gizmos
            bridge.camera_slot_save(0)
            bridge.begin_gesture()
            bridge.camera_orbit(0.4, 0.2)
            bridge.commit_gesture()
            assert bridge.undo()
            assert bridge.redo()
            assert bridge.camera_slot_recall(0)

            bridge.set_param_u32(FcParamId.PLANAR_SHADING, 1)
            bridge.set_param_u32(FcParamId.HEMI_ENABLED, 1)
            assert bridge.gizmo_place_highlight(190.0, 220.0, 347.0, 513.0)
            bridge.gizmo_pointer_move(100.0, 100.0, 347.0, 513.0)
            for _ in range(8):
                anim = bridge.gizmo_tick_fade(30.0)
            assert not anim, "Gizmo fade must settle to 0% GPU idle"
            hover = bridge.gizmo_get_hover_info(347.0, 513.0)
            assert hover.visible

            # Wave 1A: Warm Key <-> Cool Bounce, Gobo, MatCap/Toon, iTXt PNG card & 3-Slot Contact Sheet
            bridge.set_param_u32(FcParamId.WARM_KEY_COOL_BOUNCE, 1)
            bridge.set_param_f32(FcParamId.KEY_KELVIN, 3200.0)
            bridge.set_param_u32(FcParamId.GOBO_MODE, 1)
            bridge.set_param_f32(FcParamId.GOBO_SCALE, 1.25)
            bridge.set_param_f32(FcParamId.GOBO_ROTATION_DEG, 15.0)
            bridge.set_param_f32(FcParamId.GOBO_SOFTNESS, 0.35)
            bridge.set_param_u32(FcParamId.MATERIAL_PRESET, 5)
            bridge.set_param_u32(FcParamId.TOON_STEPS, 3)
            bridge.set_param_f32(FcParamId.TOON_HARDNESS, 0.9)
            bridge.set_param_u32(FcParamId.FORM_VS_CAST_SHADOW, 1)

            card_png = bridge.export_png_with_state(128, 128, transparent_bg=True)
            assert card_png[:8] == b"\x89PNG\r\n\x1a\n"
            parsed_state = bridge.parse_png_state(card_png)
            assert parsed_state is not None
            assert parsed_state["lighting"]["gobo_mode"] == "window"
            assert parsed_state["material"]["preset"] == "toon"
            assert parsed_state["value_study"]["form_vs_cast_shadow_mode"] is True

            # Plain PNG without iTXt must return None cleanly
            assert bridge.parse_png_state(png_bytes) is None

            # Custom Gobo & MatCap PNG upload/clear roundtrip
            bridge.load_gobo_png(png_bytes, "smoke_gobo")
            bridge.clear_gobo_png()
            bridge.load_matcap_png(png_bytes, "smoke_matcap")
            bridge.clear_matcap_png()

            # 3-Slot Contact Sheet (3x width)
            sheet_png = bridge.render_contact_sheet_png(96, 96, transparent_bg=True)
            assert sheet_png[:8] == b"\x89PNG\r\n\x1a\n"
            assert bridge.parse_png_state(sheet_png) is not None
            sw, sh, srgba = bridge.render_contact_sheet_rgba(96, 96, transparent_bg=True)
            assert (sw, sh) == (288, 96)
            assert len(srgba) == 288 * 96 * 4

            # Wave 1B: 3D Loomis & Perspective Grid params + GPU Ref Photo + Zero-ML analysis + Pin Key
            bridge.set_param_u32(FcParamId.LOOMIS_GUIDES_ENABLED, 1)
            bridge.set_param_f32(FcParamId.LOOMIS_OFFSET_Y, 0.05)
            bridge.set_param_f32(FcParamId.LOOMIS_SCALE, 1.1)
            bridge.set_param_u32(FcParamId.PERSPECTIVE_GRID_MODE, 3)
            bridge.set_param_f32(FcParamId.GRID_OPACITY, 0.35)

            ref_rgba = bytearray()
            for y in range(64):
                for x in range(64):
                    if x < 32:
                        ref_rgba.extend((240, 190, 140, 255))
                    else:
                        ref_rgba.extend((45, 65, 105, 255))
            bridge.load_ref_photo_rgba(bytes(ref_rgba), 64, 64)
            analysis = bridge.analyze_ref_photo()
            assert analysis["key_kelvin"] < 5500
            assert "notan_threshold_bias" in analysis

            bridge.load_ref_photo_png(card_png)
            bridge.set_param_u32(FcParamId.REF_VIEW_MODE, 3)
            bridge.set_param_f32(FcParamId.REF_SPLIT_POS, 0.5)
            bridge.set_param_u32(FcParamId.REF_FILTER_ENABLED, 1)
            az_f, el_f = bridge.estimate_key_from_pins(0.65, 0.35, 0.35, 0.65, is_rim=False)
            az_r, _el_r = bridge.estimate_key_from_pins(0.65, 0.35, 0.35, 0.65, is_rim=True)
            assert abs(az_f - az_r) > 60.0
            bridge.clear_ref_photo()

            # Wave 2: 4-Slot Scene, Socketed Prop, Diegetic Transform, Hand Rig & Custom Poses
            bridge.load_slot_builtin_asset(0, "model1")
            bridge.load_slot_builtin_asset(1, "hand_right")
            bridge.load_slot_builtin_asset(2, "prop_pen")
            bridge.set_slot_transform(1, (0.55, 0.0, 0.0), (0.0, 15.0, 0.0), 0.9)
            bridge.set_slot_socket(2, 2, 1)  # Pinch on Slot 1
            bridge.apply_hand_preset("pinch")
            bridge.hand_finger_drag(1, 0.15, shift_held=False)
            pose_dict = bridge.get_hand_pose()
            pose_dict["mirror_left"] = True
            bridge.set_hand_pose(pose_dict)
            assert bridge.get_hand_pose()["mirror_left"] is True

            saved_pose_id = bridge.save_custom_hand_pose("Krita Smoke Pinch")
            listed_poses = bridge.list_custom_hand_poses()
            assert any(p["id"] == saved_pose_id for p in listed_poses)
            bridge.delete_custom_hand_pose(saved_pose_id)

            bridge.set_active_slot(1)
            bridge.set_transform_mode(1)  # Move
            picked = bridge.pick_scene_slot(173.0, 256.0, 347.0, 513.0)
            assert picked in (-1, 0, 1, 2)
            _axis = bridge.transform_drag_begin(173.0, 256.0, 347.0, 513.0)
            _changed = bridge.transform_drag_move(190.0, 250.0, 347.0, 513.0, shift_held=True)
            _committed = bridge.transform_drag_end()
            bridge.set_transform_mode(0)
            bridge.clear_slot(2)
            bridge.clear_slot(1)


if __name__ == "__main__":
    test_header_symbol_parity()
    test_headless_347x513_and_wave2_ergonomics()
    print(
        f"PASS: {len(ALL_CONTRACT_SYMBOLS)}/{len(ALL_CONTRACT_SYMBOLS)} contracts/formcore.h symbols verified + 347x513 RGBA8 + async PNG + gizmos via {os.path.basename(str(REPO_ROOT / 'target' / 'release' / 'formcore.dll'))}"
    )
