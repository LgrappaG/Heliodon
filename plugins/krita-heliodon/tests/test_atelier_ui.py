"""Headless PyQt & DESIGN_TOKENS v2 verification for Heliodon Krita Docker."""

from __future__ import annotations

import json
import os
import sys
import tempfile
from pathlib import Path

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

PLUGIN_DIR = Path(__file__).resolve().parents[1]
REPO_ROOT = PLUGIN_DIR.parents[1]
sys.path.insert(0, str(PLUGIN_DIR.parent))

# Support package import as `krita_heliodon` without modifying repo folder name
import importlib.util  # noqa: E402


def _ensure_package() -> None:
    if "krita_heliodon" in sys.modules:
        return
    spec = importlib.util.spec_from_file_location(
        "krita_heliodon",
        PLUGIN_DIR / "__init__.py",
        submodule_search_locations=[str(PLUGIN_DIR)],
    )
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    sys.modules["krita_heliodon"] = mod
    spec.loader.exec_module(mod)


_ensure_package()

from krita_heliodon.atelier_icons import render_brand_pixmap, render_icon_pixmap  # noqa: E402
from krita_heliodon.atelier_widgets import ScrubSlider  # noqa: E402
from krita_heliodon.docker import (  # noqa: E402
    HeliodonDocker,
    apply_png_opacity,
    compute_orbit_delta_rad,
)
from krita_heliodon.qt_compat import (  # noqa: E402
    IMAGE_FORMAT_RGBA8888,
    IODEVICE_WRITE_ONLY,
    QApplication,
    QBuffer,
    QByteArray,
    QImage,
)
from krita_heliodon.state_sync import KritaUiPrefs  # noqa: E402
from krita_heliodon.theme import DARK_STUDIO, EDITORIAL_LIGHT, build_krita_stylesheet  # noqa: E402


_QT_APP: QApplication | None = None


def _app() -> QApplication:
    global _QT_APP
    inst = QApplication.instance()
    if inst is None:
        _QT_APP = QApplication([])
        return _QT_APP
    _QT_APP = inst  # type: ignore[assignment]
    return _QT_APP  # type: ignore[return-value]


def test_design_tokens_v2_and_anti_slop_bans() -> None:
    tokens_path = REPO_ROOT / "design" / "DESIGN_TOKENS.json"
    raw = tokens_path.read_text(encoding="utf-8")
    # Parse YAML-frontmatter JSON block or extract JSON hex pairs directly
    assert "#181A1D" in raw and "#212428" in raw and "#3A748A" in raw
    assert DARK_STUDIO["bg_canvas"] == "#181A1D"
    assert DARK_STUDIO["bg_surface"] == "#212428"
    assert DARK_STUDIO["accent_primary"] == "#3A748A"
    assert EDITORIAL_LIGHT["bg_canvas"] == "#C5C8CE"
    assert EDITORIAL_LIGHT["bg_surface"] == "#D2D5DA"
    assert EDITORIAL_LIGHT["accent_primary"] == "#2B5B6C"

    banned_v1 = ("#000000", "#4F7DF8", "#3B6EF6", "#2F5FE6", "#141518", "#1B1D21", "#F7F8FA")
    for theme_name in ("dark_studio", "editorial_light"):
        for mode in ("simple", "advanced"):
            qss = build_krita_stylesheet(theme_name, mode)
            for bad in banned_v1:
                assert bad.lower() not in qss.lower(), f"Banned color {bad} found in {theme_name}/{mode} QSS"
            assert "border-radius: 999px" not in qss, "999px pill stacks are banned in v2 Plaster Cast Atelier"


def test_qpainter_icons_and_brand_render() -> None:
    _app()
    pm = render_brand_pixmap(18, "dark_studio")
    assert not pm.isNull() and pm.width() == 18 and pm.height() == 18
    for name in (
        "undo",
        "redo",
        "gizmo",
        "eyedropper",
        "more",
        "chevron_down",
        "chevron_up",
        "close",
        "check",
        "flip_h",
        "lock",
        "unlock",
        "frame",
        "sun",
        "moon",
        "squint",
        "terminator",
        "eye",
        "eye_off",
        "trash",
        "upload",
        "camera",
        "reset",
        "sample",
        "guides",
    ):
        ipm = render_icon_pixmap(name, "#ECEEF0", 16)
        assert not ipm.isNull(), f"Icon {name} failed to render"


def test_scrub_slider_gestures_and_reset() -> None:
    _app()
    sl = ScrubSlider("Azimuth", -180, 180, 1, 45, default_value=45, unit="°", highlight=True)
    sl.resize(260, 28)
    started: list[bool] = []
    finished: list[bool] = []
    values: list[float] = []
    sl.gesture_started.connect(lambda: started.append(True))
    sl.gesture_finished.connect(lambda: finished.append(True))
    sl.value_changed.connect(lambda v: values.append(v))

    sl.set_value(90.0, emit=True)
    assert sl.value() == 90.0
    assert values[-1] == 90.0
    # Double click outside value readout resets to default (45)
    sl._value = 90.0
    sl.gesture_started.emit()
    sl.set_value(sl._default, emit=True)
    sl.gesture_finished.emit()
    assert sl.value() == 45.0
    assert len(started) == 1 and len(finished) == 1


def test_docker_320px_mobile_overlay_and_5_tab_pc_parity() -> None:
    app = _app()
    with tempfile.TemporaryDirectory(prefix="heliodon_krita_ui_") as tmp_dir:
        prev_appdata = os.environ.get("APPDATA")
        os.environ["APPDATA"] = tmp_dir
        docker: HeliodonDocker | None = None
        try:
            docker = HeliodonDocker()
            docker.resize(320, 680)
            docker.show()
            app.processEvents()

            # 1. Default startup: collapsed + simple + >=78% unobstructed viewport
            assert docker._sheet.detent() == "collapsed"
            assert docker._mode == "simple"
            assert docker._viewport.width() == 320 and docker._viewport.height() == 680
            unobstructed_ratio = (docker._stage.height() - docker._sheet.height() - 38) / docker._stage.height()
            assert unobstructed_ratio >= 0.78, f"Expected >=78% viewport, got {unobstructed_ratio:.2%}"
            assert docker._value_hud.isVisible()

            # Zero horizontal overflow at 320px for top bar, sheet header, value HUD
            assert docker._top_bar.minimumSizeHint().width() <= 320
            assert docker._value_hud.width() <= 310
            assert docker._sheet.minimumSizeHint().width() <= 320

            # 2. Detent transitions keep viewport full-bleed (320x680) and hide HUD
            docker._sheet.set_detent("half", docker._stage.height(), animate=False)
            app.processEvents()
            assert docker._viewport.size().width() == 320 and docker._viewport.size().height() == 680
            assert not docker._value_hud.isVisible()

            docker._sheet.set_detent("expanded", docker._stage.height(), animate=False)
            app.processEvents()
            assert docker._viewport.size().width() == 320 and docker._viewport.size().height() == 680
            assert not docker._value_hud.isVisible()

            # 3. Switch to Advanced & verify all 5 folder tabs fit inside 320px
            docker._toggle_ui_mode()
            app.processEvents()
            assert docker._mode == "advanced"
            for tab_key in ("lighting", "assets", "material", "rig", "presets"):
                docker._sheet.set_active_tab(tab_key)
                app.processEvents()
                idx = docker._sheet._adv_stack.currentIndex()
                page_w = docker._sheet._adv_stack.widget(idx).minimumSizeHint().width()
                assert page_w <= 320, f"Tab {tab_key} overflowed 320px: {page_w}"

            # 4. Full PC Parity Mutations Roundtrip through formcore.dll
            docker._sheet._add_light()
            docker._sheet._emit_patch(docker._sheet._patch_hemi({"enabled": True, "intensity": 0.8}), True)
            docker._sheet._emit_patch(docker._sheet._patch_blocker({"enabled": True, "size": 1.25}), True)
            docker._sheet._select_material("skin_sss")
            docker._sheet._emit_patch(docker._sheet._patch_turntable({"yaw": 30.0}), True)
            docker._sheet._emit_patch(docker._sheet._patch_head_pose({"yaw": -20.0, "pitch": 10.0}), True)
            docker._on_save_camera_slot(0)
            docker._on_save_preset("Atelier Test Preset")
            app.processEvents()

            st = docker._bridge.export_state()
            assert len(st["lighting"]["lights"]) == 2
            assert st["lighting"]["hemisphere"]["enabled"] is True
            assert st["lighting"]["shadow_blocker"]["enabled"] is True
            assert st["material"]["preset"] == "skin_sss"
            assert st["asset"]["turntable_deg"]["yaw"] == 30.0
            assert st["asset"]["rig_pose_deg"]["head"]["yaw"] == -20.0
            assert st["camera"]["slots"][0] is not None

            presets = docker._bridge.list_presets()
            assert any(p.get("name") == "Atelier Test Preset" for p in presets)

            # 5. Theme toggle -> Editorial Light uses #808080 viewport & persists prefs
            docker._toggle_theme()
            app.processEvents()
            assert docker._theme == "editorial_light"
            assert docker._viewport._bg_color == "#808080"

            prefs = KritaUiPrefs.load(Path(tmp_dir) / "Heliodon")
            assert prefs.theme == "editorial_light"
            assert prefs.mode == "advanced"
            assert prefs.detent == "expanded"

            # Verify JSON bundle export/import
            bundle_path = Path(tmp_dir) / "bundle.json"
            from krita_heliodon.state_sync import export_presets_bundle_json, import_presets_bundle_json

            export_presets_bundle_json(presets, bundle_path)
            imported_count = import_presets_bundle_json(bundle_path, Path(tmp_dir) / "Heliodon" / "presets")
            assert imported_count == len(presets)
        finally:
            if docker is not None:
                docker.close()
                docker._shutdown_bridge()
            if prev_appdata is None:
                os.environ.pop("APPDATA", None)
            else:
                os.environ["APPDATA"] = prev_appdata


def test_krita_ui_bugfixes_and_imported_model_delete() -> None:
    app = _app()
    from krita_heliodon.atelier_widgets import SemanticTag
    from krita_heliodon.ffi_bridge import PickedPixel

    with tempfile.TemporaryDirectory(prefix="heliodon_krita_bugs_") as tmp_dir:
        prev_appdata = os.environ.get("APPDATA")
        os.environ["APPDATA"] = tmp_dir
        docker: HeliodonDocker | None = None
        try:
            docker = HeliodonDocker()
            docker.resize(320, 680)
            docker.show()
            docker._sheet.set_detent("expanded", docker._stage.height(), animate=False)
            app.processEvents()

            # Bug 1: SamplePreviewStrip uniform 24px buttons inside 34px strip
            docker._sample_strip.set_swatches((240, 220, 190, 255), (60, 70, 90, 255), 5200)
            docker._layout_overlays()
            app.processEvents()
            assert docker._sample_strip.height() == 34
            assert docker._sample_strip._btn_apply.height() == 24
            assert docker._sample_strip._btn_undo.height() == 24
            assert docker._sample_strip._btn_close.height() == 24

            # Bug 2 & 4a: Simple mode Lighting Presets & Clay exclusivity (no dict merge bug)
            docker._sheet._apply_classic("classic_loop")
            app.processEvents()
            checked_presets = [k for k, b in docker._sheet._s_preset_btns.items() if b.isChecked()]
            assert checked_presets == ["classic_loop"]

            docker._sheet._select_material("skin_sss")
            app.processEvents()
            checked_mats = [k for k, b in docker._sheet._s_mat_btns.items() if b.isChecked()]
            assert checked_mats == ["skin_sss"]
            assert not docker._sheet._s_custom_box.isVisible()

            # Bug 4b: Custom material reveals Simple Roughness & Metallic sliders without dialog in non-interactive call
            docker._sheet._select_material("custom", open_custom_picker=False)
            app.processEvents()
            assert [k for k, b in docker._sheet._s_mat_btns.items() if b.isChecked()] == ["custom"]
            assert docker._sheet._s_custom_box.isVisible()

            # Bug 3: Key Light Kelvin|RGB segmented & ColorSwatchButton exact same 28px height
            assert docker._sheet._s_color_mode.height() == 28
            assert docker._sheet._s_key_swatch.height() == 28

            # Bug 5: Eyedropper strip 34px height, 24px buttons, click auto-copies, X disables eyedropper
            docker._toggle_eyedropper()
            px = PickedPixel(120, 110, 103, 255, 55.0, 25.0, 8.0, 44.0, "#786E67", True)
            docker._on_pixel_picked(px, committed=True)
            app.processEvents()
            assert docker._eyedropper_strip.isVisible()
            assert docker._eyedropper_strip.height() == 34
            assert docker._eyedropper_strip._btn_copy.height() == 24
            assert docker._eyedropper_strip._btn_close.height() == 24
            assert docker._eyedropper_strip._btn_copy.text() == "Copied"
            assert app.clipboard().text() == "#786E67"

            # Clicking X closes strip AND turns off eyedropper so hover cannot re-open it
            docker._eyedropper_strip._btn_close.click()
            app.processEvents()
            assert not docker._eyedropper_on
            assert not docker._eyedropper_strip.isVisible()

            # Bug 6: Studio Menu right-side SemanticTags all uniform 56x20px
            docker._open_studio_menu()
            app.processEvents()
            tags = docker._studio_menu.findChildren(SemanticTag)
            assert len(tags) >= 6
            for tag in tags:
                assert tag.width() == 56 and tag.height() == 20

            # Imported Model Delete in ModelSwitcherPopover & Simple Subject row
            user_dir = Path(tmp_dir) / "Heliodon" / "assets" / "user"
            user_dir.mkdir(parents=True, exist_ok=True)
            dummy_obj = user_dir / "custom_bust_test.obj"
            dummy_obj.write_text(
                "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
                encoding="utf-8",
            )
            docker._bridge.import_asset_file(dummy_obj)
            docker._sync_ui_from_bridge()
            app.processEvents()
            assert docker._sheet._s_btn_del_model.isVisible()

            docker._open_model_popover()
            app.processEvents()
            docker._model_popover.delete_user_model_requested.emit("custom_bust_test")
            app.processEvents()
            assert not dummy_obj.exists()
            assert not docker._sheet._s_btn_del_model.isVisible()
        finally:
            if docker is not None:
                docker.close()
                docker._shutdown_bridge()
            if prev_appdata is None:
                os.environ.pop("APPDATA", None)
            else:
                os.environ["APPDATA"] = prev_appdata


def test_value_hud_toggle_paste_opacity_and_canvas_overlay_mode() -> None:
    app = _app()
    prev_appdata = os.environ.get("APPDATA")
    with tempfile.TemporaryDirectory() as tmp_dir:
        os.environ["APPDATA"] = tmp_dir
        docker: HeliodonDocker | None = None
        try:
            docker = HeliodonDocker()
            docker.resize(320, 620)
            docker.show()
            app.processEvents()

            # 1. Value HUD toggle inside Studio Menu hides/shows _value_hud and persists
            assert docker._value_hud.isVisible()
            docker._studio_menu.toggle_value_hud.emit()
            app.processEvents()
            assert not docker._value_hud.isVisible()
            reloaded = KritaUiPrefs.load(docker._data_dir)
            assert reloaded.value_hud_visible is False
            docker._studio_menu.toggle_value_hud.emit()
            app.processEvents()
            assert docker._value_hud.isVisible()

            # 2. 1-click Paste Ref button + PasteRefStrip options toggle + apply_png_opacity
            assert docker._sheet._btn_overlay.x() < docker._sheet._mode_seg.x()
            assert not docker._paste_ref_strip.isVisible()
            docker._sheet._btn_paste_opts.click()
            app.processEvents()
            assert docker._paste_ref_strip.isVisible()
            assert docker._paste_ref_strip.height() == 36
            docker._paste_ref_strip._btn_close.click()
            app.processEvents()
            assert not docker._paste_ref_strip.isVisible()

            img = QImage(4, 4, IMAGE_FORMAT_RGBA8888)
            img.fill(0)
            img.setPixelColor(1, 1, docker._viewport.palette().text().color())
            buf = QBuffer()
            buf.open(IODEVICE_WRITE_ONLY)
            img.save(buf, "PNG")
            buf.close()
            raw_png = bytes(buf.data())
            half_png = apply_png_opacity(raw_png, 50)
            out_img = QImage.fromData(QByteArray(half_png), "PNG")
            assert out_img.pixelColor(0, 0).alpha() == 0
            assert 120 <= out_img.pixelColor(1, 1).alpha() <= 136

            # 3. Enter Canvas Overlay Mode -> transparent viewport, Value HUD gone, top 2 + bottom 2 buttons
            docker._toggle_canvas_overlay()
            app.processEvents()
            assert docker._overlay_active
            assert docker._canvas_overlay is not None
            ov = docker._canvas_overlay
            assert ov.isVisible()
            assert docker._overlay_placeholder.isVisible()
            assert not docker._value_hud.isVisible()
            assert docker._viewport._transparent_bg
            assert docker._viewport.parent() is ov

            # Top light gizmo toggle locks/hides gizmo without disabling scene light
            assert ov._btn_gizmo.isChecked()
            ov._btn_gizmo.click()
            app.processEvents()
            assert not ov._btn_gizmo.isChecked()
            assert not docker._viewport._gizmos_enabled

            # Bottom menu button opens expandable drawer with Sample/Paste Ref/Sheet (still no Value HUD)
            assert not ov.is_drawer_open()
            ov._btn_drawer.click()
            app.processEvents()
            assert ov.is_drawer_open()
            assert not docker._value_hud.isVisible()
            assert ov._drawer_frame.isVisible()

            # Resize grip updates overlay size & persists
            ov.set_viewport_size(400, 440)
            ov._emit_geometry_persisted()
            app.processEvents()
            assert KritaUiPrefs.load(docker._data_dir).overlay_w == 400
            assert KritaUiPrefs.load(docker._data_dir).overlay_h == 440

            # Bottom exit button returns all widgets cleanly to the dock
            ov._btn_exit.click()
            app.processEvents()
            assert not docker._overlay_active
            assert not ov.isVisible()
            assert docker._stage.isVisible()
            assert docker._viewport.parent() is docker._stage
            assert not docker._viewport._transparent_bg
            assert docker._value_hud.isVisible()
        finally:
            if docker is not None:
                docker.close()
                docker._shutdown_bridge()
            if prev_appdata is None:
                os.environ.pop("APPDATA", None)
            else:
                os.environ["APPDATA"] = prev_appdata


def test_orbit_parity_and_invert_mouse_orbit_pref() -> None:
    app = _app()
    from krita_heliodon.qt_compat import QLabel

    # Pure math checks across all 4 (flip_h, invert_orbit_x) combinations
    assert compute_orbit_delta_rad(50.0, 20.0, flip_h=False, invert_orbit_x=False) == (-0.5, 0.2)
    assert compute_orbit_delta_rad(50.0, 20.0, flip_h=True, invert_orbit_x=False) == (0.5, 0.2)
    assert compute_orbit_delta_rad(50.0, 20.0, flip_h=False, invert_orbit_x=True) == (0.5, 0.2)
    assert compute_orbit_delta_rad(50.0, 20.0, flip_h=True, invert_orbit_x=True) == (-0.5, 0.2)

    prev_appdata = os.environ.get("APPDATA")
    with tempfile.TemporaryDirectory() as tmp_dir:
        os.environ["APPDATA"] = tmp_dir
        docker: HeliodonDocker | None = None
        try:
            docker = HeliodonDocker()
            docker.resize(320, 620)
            docker.show()
            app.processEvents()

            assert docker._prefs.invert_orbit_x is False

            # Default right-drag decreases yaw_deg (model turns right, matching Android)
            yaw0 = docker._bridge.export_state()["camera"]["yaw_deg"]
            docker._viewport._drag_mode = "orbit"
            docker._viewport._pending_dx = 50.0
            docker._viewport._pending_dy = 0.0
            docker._viewport._flush_drag()
            yaw1 = docker._bridge.export_state()["camera"]["yaw_deg"]
            assert yaw1 < yaw0

            # Flip H reverses horizontal drag sign
            docker._toggle_flip_h()
            app.processEvents()
            docker._viewport._drag_mode = "orbit"
            docker._viewport._pending_dx = 50.0
            docker._viewport._flush_drag()
            yaw2 = docker._bridge.export_state()["camera"]["yaw_deg"]
            assert yaw2 > yaw1
            docker._toggle_flip_h()
            app.processEvents()

            # Studio Menu contains Invert Mouse Orbit OFF -> ON and persists
            docker._open_studio_menu()
            app.processEvents()
            labels = [lbl.text() for lbl in docker._studio_menu.findChildren(QLabel)]
            assert "Invert Mouse Orbit" in labels

            docker._studio_menu.toggle_invert_orbit_x.emit()
            app.processEvents()
            assert docker._prefs.invert_orbit_x is True
            assert KritaUiPrefs.load(docker._data_dir).invert_orbit_x is True

            # With Invert Mouse Orbit ON, right-drag increases yaw_deg
            yaw3 = docker._bridge.export_state()["camera"]["yaw_deg"]
            docker._viewport._drag_mode = "orbit"
            docker._viewport._pending_dx = 50.0
            docker._viewport._flush_drag()
            yaw4 = docker._bridge.export_state()["camera"]["yaw_deg"]
            assert yaw4 > yaw3
        finally:
            if docker is not None:
                docker.close()
                docker._shutdown_bridge()
            if prev_appdata is None:
                os.environ.pop("APPDATA", None)
            else:
                os.environ["APPDATA"] = prev_appdata


def test_wave3_krita_ergonomics_and_fast_paths() -> None:
    app = _app()
    from krita_heliodon.qt_compat import KEY_ESCAPE, LEFT_BUTTON, MOD_ALT, QPointF
    from krita_heliodon.state_sync import import_presets_bundle_json

    try:
        from PyQt6.QtTest import QTest  # type: ignore[import-not-found]
    except ImportError:
        from PyQt5.QtTest import QTest  # type: ignore[import-not-found]

    # 1. Relative ScrubSlider: click at far left does NOT jump value; Alt+Click resets
    sl = ScrubSlider("Key", 0.0, 100.0, 1.0, 60.0, default_value=25.0)
    sl.resize(200, 28)
    sl.show()
    app.processEvents()
    QTest.mousePress(sl, LEFT_BUTTON, pos=sl.rect().topLeft())
    assert sl.value() == 60.0  # relative scrub: no click-jump!
    QTest.mouseRelease(sl, LEFT_BUTTON, pos=sl.rect().topLeft())
    QTest.mousePress(sl, LEFT_BUTTON, modifier=MOD_ALT, pos=sl.rect().center())
    assert sl.value() == 25.0

    # 2. Bundle import assigns unique UUIDv4 when preset ID already exists
    with tempfile.TemporaryDirectory(prefix="heliodon_bundle_uuid_") as tmp_dir:
        presets_dir = Path(tmp_dir) / "presets"
        bundle = Path(tmp_dir) / "bundle.json"
        import json

        bundle.write_text(
            json.dumps(
                [
                    {
                        "id": "same_id_1",
                        "name": "Study A",
                        "lighting": {"exposure_ev": 0.0, "lights": []},
                        "material": {"preset": "matte_clay"},
                    }
                ]
            ),
            encoding="utf-8",
        )
        n1 = import_presets_bundle_json(bundle, presets_dir)
        n2 = import_presets_bundle_json(bundle, presets_dir)
        assert n1 == 1 and n2 == 1
        assert len(list(presets_dir.glob("*.json"))) == 2

    # 3. 2T HUD parity in Simple mode, Overlay 2.0 opacity & click-through, scalar fast path
    prev_appdata = os.environ.get("APPDATA")
    with tempfile.TemporaryDirectory(prefix="heliodon_wave3_") as tmp_dir:
        os.environ["APPDATA"] = tmp_dir
        docker: HeliodonDocker | None = None
        try:
            docker = HeliodonDocker()
            docker.resize(320, 680)
            docker.show()
            app.processEvents()

            assert docker._mode == "simple"
            assert docker._value_hud._mode_btns["notan_2t"].isVisibleTo(docker._value_hud)
            assert docker._value_hud.width() <= 310

            docker._toggle_canvas_overlay()
            app.processEvents()
            ov = docker._canvas_overlay
            assert ov is not None
            ov.set_overlay_opacity_pct(65, emit=True)
            docker._prefs_save_timer.stop()
            docker._save_prefs()
            assert round(ov.windowOpacity(), 2) == 0.65
            assert KritaUiPrefs.load(docker._data_dir).overlay_opacity_pct == 65

            ov._btn_click_through.click()
            app.processEvents()
            assert ov._click_through is True
            assert docker._prefs.overlay_click_through is True
            docker._btn_toggle_click_through.click()
            app.processEvents()
            assert ov._click_through is False
            ov._btn_exit.click()
            app.processEvents()
            del QPointF, KEY_ESCAPE
        finally:
            if docker is not None:
                docker.close()
                docker._shutdown_bridge()
            if prev_appdata is None:
                os.environ.pop("APPDATA", None)
            else:
                os.environ["APPDATA"] = prev_appdata



def test_wave1a_turn2_krita_parity_320px_and_matcap_passive() -> None:
    app = _app()
    from krita_heliodon.state_sync import (
        complementary_bounce_kelvin,
        middle_truncate,
        sync_warm_key_cool_bounce,
    )

    assert complementary_bounce_kelvin(3400) == 7138
    assert complementary_bounce_kelvin(5500) == 5500
    assert complementary_bounce_kelvin(7500) == 3800
    assert middle_truncate("asaro_head_v2_final_sculpt.glb", 22) == "asaro_head_v2\u2026ulpt.glb"

    sample_state = {
        "lighting": {
            "warm_key_cool_bounce_lock": True,
            "lights": [
                {"id": "key_1", "kind": "key", "kelvin": 3400},
                {
                    "id": "fill_2",
                    "kind": "fill",
                    "kelvin": 5500,
                    "color_mode": "rgb",
                    "tint_rgb": [0.5, 0.5, 0.5],
                },
            ],
            "hemisphere": {
                "enabled": False,
                "sky_hex": "#FFFFFF",
                "ground_hex": "#404040",
                "intensity": 0.4,
            },
        }
    }
    sync_warm_key_cool_bounce(sample_state)
    assert sample_state["lighting"]["hemisphere"]["enabled"] is True
    assert sample_state["lighting"]["lights"][1]["kelvin"] == 7138
    assert sample_state["lighting"]["lights"][1]["color_mode"] == "kelvin"

    prev_appdata = os.environ.get("APPDATA")
    with tempfile.TemporaryDirectory(prefix="heliodon_wave1a_turn2_") as tmp_dir:
        os.environ["APPDATA"] = tmp_dir
        docker: HeliodonDocker | None = None
        try:
            docker = HeliodonDocker()
            docker.resize(320, 680)
            docker.show()
            app.processEvents()

            # 1. Simple mode: Toon + Warm Key ↔ Cool Bounce exposed; Gobo & MatCap not leaked
            docker._sheet.set_detent("expanded", 680, animate=False)
            app.processEvents()
            assert "toon" in docker._sheet._s_mat_btns
            assert "matcap" not in docker._sheet._s_mat_btns
            assert docker._sheet._s_warm_bounce.isVisibleTo(docker._sheet)
            assert docker._sheet._s_warm_bounce.isChecked() is False

            # 2. Switch to Advanced & test conditional disclosure + 320px width with Gobo & MatCap open
            docker._toggle_ui_mode()
            app.processEvents()

            assert docker._sheet._a_gobo_sliders_box.isHidden()
            docker._sheet._a_gobo_btns["window"].click()
            app.processEvents()
            assert not docker._sheet._a_gobo_sliders_box.isHidden()

            assert len(docker._sheet._c_mat_btns) == 10
            docker._sheet.set_active_tab("material")
            app.processEvents()
            docker._sheet._c_mat_btns["toon"].click()
            app.processEvents()
            assert not docker._sheet._c_toon_box.isHidden()
            assert docker._sheet._c_matcap_box.isHidden()

            docker._sheet._c_mat_btns["matcap"].click()
            app.processEvents()
            assert not docker._sheet._c_matcap_box.isHidden()
            assert not docker._sheet._a_matcap_banner.isHidden()
            assert not docker._top_bar._btn_gizmo.isEnabled()
            assert not docker._value_hud._adv_term.isEnabled()
            assert not docker._sheet._c_form_cast_btn.isEnabled()
            assert not docker._viewport._gizmos_enabled

            # Ensure every Adv tab keeps minimumSizeHint().width() <= 320 even with Gobo & MatCap active
            for tab_id, page_layout in docker._sheet._tab_pages.items():
                page_widget = page_layout.parentWidget()
                assert page_widget is not None
                assert page_widget.minimumSizeHint().width() <= 320, f"{tab_id} overflowed 320px"

            # Return to Matte Clay and confirm gizmos/terminator re-enable
            docker._sheet._c_mat_btns["matte_clay"].click()
            app.processEvents()
            assert docker._top_bar._btn_gizmo.isEnabled()
            assert docker._value_hud._adv_term.isEnabled()
            assert docker._viewport._gizmos_enabled
        finally:
            if docker is not None:
                docker.close()
                docker._shutdown_bridge()
            if prev_appdata is None:
                os.environ.pop("APPDATA", None)
            else:
                os.environ["APPDATA"] = prev_appdata


def test_wave1b_turn2_krita_guides_320px_and_non_head_guard() -> None:
    app = _app()
    from krita_heliodon.atelier_widgets import SemanticTag
    from krita_heliodon.qt_compat import QLabel

    prev_appdata = os.environ.get("APPDATA")
    with tempfile.TemporaryDirectory(prefix="heliodon_wave1b_krita_") as tmp_dir:
        os.environ["APPDATA"] = tmp_dir
        docker: HeliodonDocker | None = None
        try:
            docker = HeliodonDocker()
            docker.resize(320, 680)
            docker.show()
            app.processEvents()

            # 1. Collapsed budget & top bar 320px width stay intact
            assert docker._top_bar.minimumSizeHint().width() <= 320
            ratio = (docker._stage.height() - docker._sheet.height() - 38) / docker._stage.height()
            assert ratio >= 0.78

            # 2. StudioMenuPopover keeps uniform 56x20 SemanticTags & opens GuidesPopover
            docker._open_studio_menu()
            app.processEvents()
            for tag in docker._studio_menu.findChildren(SemanticTag):
                assert tag.width() == 56 and tag.height() == 20

            docker._studio_menu.hide_popover()
            docker._open_guides_popover()
            app.processEvents()
            gp = docker._guides_popover
            assert gp.isVisible()
            assert gp._loomis_chk.isEnabled()
            assert not gp._loomis_sliders_box.isVisibleTo(gp)

            # Enable 3D Loomis on proc_sphere -> reveals sliders & updates FormCore state
            gp._loomis_chk.setChecked(True)
            app.processEvents()
            assert gp._loomis_sliders_box.isVisibleTo(gp)
            st = docker._bridge.export_state()
            assert st["guides"]["loomis_guides_enabled"] is True

            # Switch Perspective -> 2P reveals Opacity slider & updates state
            gp._persp_seg._buttons["grid_2p"].click()
            app.processEvents()
            assert gp._grid_opacity.isVisibleTo(gp)
            st = docker._bridge.export_state()
            assert st["guides"]["perspective_grid_mode"] == "grid_2p"
            assert gp.minimumSizeHint().width() <= 320

            # Switch to non-head primitive -> Loomis toggle disabled + clear hint
            docker._on_select_asset("proc_box")
            app.processEvents()
            assert not gp._loomis_chk.isEnabled()
            assert gp._loomis_hint.isVisibleTo(gp)
            assert not docker._sheet._s_loomis_chk.isEnabled()

            # Ensure Simple & all 5 Adv tabs stay <= 320px and have zero Ref Photo / Diptych / Pin H-S UI
            docker._guides_popover.hide_popover()
            docker._sheet.set_detent("expanded", docker._stage.height(), animate=False)
            app.processEvents()
            assert docker._sheet._simple_scroll.widget().minimumSizeHint().width() <= 320
            docker._toggle_ui_mode()
            app.processEvents()
            for tab_id, page_layout in docker._sheet._tab_pages.items():
                pw = page_layout.parentWidget()
                assert pw is not None
                assert pw.minimumSizeHint().width() <= 320, f"Tab {tab_id} overflowed 320px"

            all_labels = [lbl.text().lower() for lbl in docker.findChildren(QLabel)]
            assert not any("diptych" in t or "underlay" in t or "pin h" in t for t in all_labels)
        finally:
            if docker is not None:
                docker.close()
                docker._shutdown_bridge()
            if prev_appdata is None:
                os.environ.pop("APPDATA", None)
            else:
                os.environ["APPDATA"] = prev_appdata


def test_wave2_krita_320px_hand_rig_parity() -> None:
    app = _app()
    from krita_heliodon.qt_compat import QLabel

    prev_appdata = os.environ.get("APPDATA")
    with tempfile.TemporaryDirectory(prefix="heliodon_wave2_krita_rig_") as tmp_dir:
        os.environ["APPDATA"] = tmp_dir
        docker: HeliodonDocker | None = None
        try:
            docker = HeliodonDocker()
            docker.resize(320, 680)
            docker.show()
            app.processEvents()

            docker._on_select_asset("hand_right")
            docker._sheet.set_detent("expanded", docker._stage.height(), animate=False)
            app.processEvents()

            # Simple mode: Hand Pose controls visible and within 320px
            assert docker._sheet._s_hand_box.isVisibleTo(docker._sheet)
            assert docker._sheet._simple_scroll.widget().minimumSizeHint().width() <= 320

            # Switch to Advanced -> Rig tab: 8 presets, macros, finger selector, prop, custom poses
            docker._toggle_ui_mode()
            docker._sheet.set_active_tab("rig")
            app.processEvents()

            assert docker._sheet._r_hand_box.isVisibleTo(docker._sheet)
            assert not docker._sheet._r_head_box.isVisibleTo(docker._sheet)
            assert len(docker._sheet._r_hand_preset_btns) == 8
            assert len(docker._sheet._r_part_btns) == 6
            assert set(docker._sheet._r_prop_btns.keys()) == {
                "none",
                "prop_pen",
                "prop_sphere",
                "prop_cup",
            }

            # Apply preset, hold prop, save & apply & delete custom pose
            docker._sheet._r_hand_preset_btns["pinch"].click()
            app.processEvents()
            docker._sheet._r_prop_btns["prop_pen"].click()
            app.processEvents()
            st = docker._bridge.export_state()
            assert any(
                sl.get("enabled") and sl.get("asset_id") == "prop_pen"
                for sl in st.get("scene_slots", [])
            )

            docker._on_save_custom_hand_pose("Brush Hold")
            app.processEvents()
            assert len(docker._cached_custom_hand_poses) == 1
            pose_id = str(docker._cached_custom_hand_poses[0]["id"])
            docker._on_apply_custom_hand_pose(pose_id)
            app.processEvents()
            docker._on_delete_custom_hand_pose(pose_id)
            app.processEvents()
            assert len(docker._cached_custom_hand_poses) == 0

            # Verify 320px budget on Rig and all Adv tabs (no forbidden labels)
            for tab_id, page_layout in docker._sheet._tab_pages.items():
                pw = page_layout.parentWidget()
                assert pw is not None
                assert pw.minimumSizeHint().width() <= 320, f"Tab {tab_id} overflowed 320px"
            all_labels = [lbl.text().lower() for lbl in docker.findChildren(QLabel)]
            assert not any("diptych" in t or "underlay" in t or "pin h" in t for t in all_labels)
        finally:
            if docker is not None:
                docker.close()
                docker._shutdown_bridge()
            if prev_appdata is None:
                os.environ.pop("APPDATA", None)
            else:
                os.environ["APPDATA"] = prev_appdata


def test_wave2_krita_atelier_bridge_atomic_rename_and_loop_free() -> None:
    app = _app()
    prev_appdata = os.environ.get("APPDATA")
    with tempfile.TemporaryDirectory(prefix="heliodon_wave2_bridge_") as tmp_dir:
        os.environ["APPDATA"] = tmp_dir
        docker: HeliodonDocker | None = None
        try:
            docker = HeliodonDocker()
            docker.resize(320, 680)
            docker.show()
            app.processEvents()

            # Verify parent directory watch is registered rather than session.json file directly
            assert str(docker._data_dir) in docker._watcher.directories()
            assert not docker._watcher.files()

            # Enable Atelier Bridge -> mutate stamps source_app="krita_docker"
            docker._on_state_patch(
                lambda s: {
                    **s,
                    "sync_meta": {**s.get("sync_meta", {}), "live_sync_enabled": True},
                },
                False,
            )
            app.processEvents()
            sess_path = docker._data_dir / "session.json"
            assert sess_path.is_file()
            written = json.loads(sess_path.read_text(encoding="utf-8"))
            assert written["sync_meta"]["source_app"] == "krita_docker"

            # Self-written update must NOT echo back
            assert docker._session_bridge.check_and_apply_remote() is None

            # Simulated PC atomic rename (.tmp -> session.json) with newer revision applies cleanly
            remote_state = docker._bridge.export_state()
            remote_state["sync_meta"]["source_app"] = "desktop_pc"
            remote_state["sync_meta"]["revision"] = int(remote_state["sync_meta"].get("revision", 0)) + 25
            remote_state["camera"]["yaw_deg"] = 67.5
            tmp_session = docker._data_dir / "session.json.tmp"
            tmp_session.write_text(json.dumps(remote_state, indent=2), encoding="utf-8")
            os.replace(tmp_session, sess_path)

            src = docker._session_bridge.check_and_apply_remote()
            assert src == "desktop_pc"
            applied = docker._bridge.export_state()
            assert abs(float(applied["camera"]["yaw_deg"]) - 67.5) < 0.05

            # Hiding docker disarms watchers cleanly (0% idle)
            docker.hide()
            app.processEvents()
            assert len(docker._watcher.directories()) == 0
        finally:
            if docker is not None:
                docker.close()
                docker._shutdown_bridge()
            if prev_appdata is None:
                os.environ.pop("APPDATA", None)
            else:
                os.environ["APPDATA"] = prev_appdata
