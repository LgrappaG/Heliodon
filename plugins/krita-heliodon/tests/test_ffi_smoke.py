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


if __name__ == "__main__":
    test_header_symbol_parity()
    test_headless_347x513_and_wave2_ergonomics()
    print(
        f"PASS: {len(ALL_CONTRACT_SYMBOLS)}/{len(ALL_CONTRACT_SYMBOLS)} contracts/formcore.h symbols verified + 347x513 RGBA8 + async PNG + gizmos via {os.path.basename(str(REPO_ROOT / 'target' / 'release' / 'formcore.dll'))}"
    )
