"""Canonical HeliodonState helpers, color math, UI prefs, user assets & presets I/O."""

from __future__ import annotations

import json
import math
import os
import re
import shutil
import time
import uuid
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable

from .ffi_bridge import FormCoreBridge, FormCoreError

SOURCE_APP = "krita_docker"

BUILTIN_HEAD_MODELS: tuple[tuple[str, str], ...] = (
    ("model1", "Model 01 · Sculpted Head"),
    ("model2", "Model 02 · Planar Bust Detail"),
    ("model3", "Model 03 · Planar Bust Basic"),
    ("model4", "Model 04 · Portrait Bust"),
    ("model5", "Model 05 · Sculpted Head B"),
)

BUILTIN_HAND_MODELS: tuple[tuple[str, str], ...] = (
    ("hand_right", "Articulated Hand"),
)

PROP_MODELS: tuple[dict[str, str], ...] = (
    {
        "id": "prop_pen",
        "label": "Pen",
        "default_socket": "pinch",
        "recommended_preset": "pinch",
    },
    {
        "id": "prop_sphere",
        "label": "Sphere",
        "default_socket": "palm",
        "recommended_preset": "grasp",
    },
    {
        "id": "prop_cup",
        "label": "Cup",
        "default_socket": "palm",
        "recommended_preset": "cup",
    },
)

HAND_PRESETS: tuple[tuple[str, str], ...] = (
    ("open", "Open"),
    ("relaxed", "Relaxed"),
    ("fist", "Fist"),
    ("pinch", "Pinch"),
    ("point", "Point"),
    ("peace", "Peace"),
    ("grasp", "Grasp"),
    ("cup", "Cup"),
)

HAND_FINGER_NAMES: tuple[str, ...] = ("Thumb", "Index", "Middle", "Ring", "Pinky")

PRIMITIVE_MODELS: tuple[tuple[str, str], ...] = (
    ("proc_sphere", "Sphere"),
    ("proc_box", "Cube"),
    ("proc_cylinder", "Cylinder"),
    ("proc_cone", "Cone"),
    ("proc_torus", "Torus"),
    ("proc_cluster", "Study Cluster"),
)

CLASSIC_PRESETS: tuple[dict[str, Any], ...] = (
    {
        "id": "classic_rembrandt",
        "label": "Rembrandt",
        "azimuth_deg": 45.0,
        "elevation_deg": 42.0,
        "intensity": 2.8,
        "kelvin": 5200,
    },
    {
        "id": "classic_loop",
        "label": "Loop",
        "azimuth_deg": 32.0,
        "elevation_deg": 28.0,
        "intensity": 2.6,
        "kelvin": 5500,
    },
    {
        "id": "classic_split",
        "label": "Split",
        "azimuth_deg": 88.0,
        "elevation_deg": 8.0,
        "intensity": 3.0,
        "kelvin": 4800,
    },
    {
        "id": "classic_butterfly",
        "label": "Butterfly",
        "azimuth_deg": 0.0,
        "elevation_deg": 50.0,
        "intensity": 2.7,
        "kelvin": 5500,
    },
    {
        "id": "classic_rim_drama",
        "label": "Rim Drama",
        "azimuth_deg": -140.0,
        "elevation_deg": 26.0,
        "intensity": 3.4,
        "kelvin": 6400,
    },
)

MATERIALS: tuple[dict[str, Any], ...] = (
    {
        "id": "matte_clay",
        "label": "Matte Clay",
        "short": "Clay",
        "swatch": "#9CA3AF",
        "roughness": 0.88,
        "metallic": 0.0,
        "sss_weight": 0.0,
        "fresnel_rim_weight": 0.0,
    },
    {
        "id": "skin_sss",
        "label": "Skin SSS",
        "short": "Skin",
        "swatch": "#D69E7E",
        "roughness": 0.44,
        "metallic": 0.0,
        "sss_weight": 0.85,
        "fresnel_rim_weight": 0.18,
    },
    {
        "id": "metallic",
        "label": "Metallic",
        "short": "Metal",
        "swatch": "#B8C2CE",
        "roughness": 0.24,
        "metallic": 0.92,
        "sss_weight": 0.0,
        "fresnel_rim_weight": 0.12,
    },
    {
        "id": "fresnel",
        "label": "Fresnel",
        "short": "Fresnel",
        "swatch": "#3A748A",
        "roughness": 0.5,
        "metallic": 0.0,
        "sss_weight": 0.0,
        "fresnel_rim_weight": 0.9,
    },
    {
        "id": "toon",
        "label": "Toon",
        "short": "Toon",
        "swatch": "#E2C379",
        "roughness": 0.72,
        "metallic": 0.0,
        "sss_weight": 0.0,
        "fresnel_rim_weight": 0.0,
    },
    {
        "id": "hair",
        "label": "Hair",
        "short": "Hair",
        "swatch": "#6E5340",
        "roughness": 0.34,
        "metallic": 0.0,
        "sss_weight": 0.0,
        "fresnel_rim_weight": 0.15,
    },
    {
        "id": "cloth",
        "label": "Cloth",
        "short": "Cloth",
        "swatch": "#6B8E9B",
        "roughness": 0.82,
        "metallic": 0.0,
        "sss_weight": 0.0,
        "fresnel_rim_weight": 0.08,
    },
    {
        "id": "ceramic",
        "label": "Ceramic",
        "short": "Ceramic",
        "swatch": "#DCE3E8",
        "roughness": 0.28,
        "metallic": 0.0,
        "sss_weight": 0.0,
        "fresnel_rim_weight": 0.12,
    },
    {
        "id": "matcap",
        "label": "MatCap",
        "short": "MatCap",
        "swatch": "#C87D5C",
        "roughness": 0.5,
        "metallic": 0.0,
        "sss_weight": 0.0,
        "fresnel_rim_weight": 0.0,
    },
    {
        "id": "custom",
        "label": "Custom",
        "short": "Custom",
        "swatch": "#7C9885",
        "roughness": 0.55,
        "metallic": 0.0,
        "sss_weight": 0.0,
        "fresnel_rim_weight": 0.15,
    },
)

SIMPLE_MATERIAL_IDS: tuple[str, ...] = (
    "matte_clay",
    "skin_sss",
    "metallic",
    "fresnel",
    "toon",
    "custom",
)
SIMPLE_MATERIALS: tuple[dict[str, Any], ...] = tuple(
    m for m in MATERIALS if m["id"] in SIMPLE_MATERIAL_IDS
)

GOBO_MODES: tuple[tuple[str, str], ...] = (
    ("window", "Window"),
    ("blinds", "Blinds"),
    ("foliage", "Foliage"),
    ("arch", "Arch"),
)

MATCAP_PRESETS: tuple[tuple[int, str], ...] = (
    (0, "Plaster"),
    (1, "Terra"),
    (2, "Ceramic"),
    (3, "Bronze"),
)

CLAY_SWATCHES: tuple[str, ...] = ("#C4B9AD", "#D8C5B4", "#9FA3AB", "#B88B72", "#DFDFDA")

HDRIS: tuple[tuple[str, str], ...] = (
    ("softbox_dome", "Softbox Dome"),
    ("north_light", "North Light"),
    ("warm_rim", "Warm Rim"),
    ("golden_sky", "Golden Sky"),
)

LENSES: tuple[int, ...] = (24, 35, 50, 85, 135)

VALUE_MODES_SIMPLE: tuple[tuple[str, str], ...] = (
    ("off", "Color"),
    ("oklab", "OKLab"),
    ("notan_2t", "2T"),
    ("notan_3t", "3T"),
)

VALUE_MODES_ADV: tuple[tuple[str, str], ...] = (
    ("off", "Off"),
    ("rec709", "Rec709"),
    ("oklab", "OKLab"),
    ("notan_2t", "2T"),
    ("notan_3t", "3T"),
    ("notan_5t", "5T"),
    ("silhouette", "Silh"),
)

LIGHT_KINDS: tuple[str, ...] = ("key", "fill", "rim", "area", "point")
PERSPECTIVE_GRID_MODES: tuple[tuple[str, str], ...] = (
    ("off", "Off"),
    ("horizon", "Horiz"),
    ("grid_1p", "1P"),
    ("grid_2p", "2P"),
)
NON_HEAD_LOOMIS_IDS = frozenset(
    {
        "hand_right",
        "proc_box",
        "proc_cylinder",
        "proc_cone",
        "proc_torus",
        "proc_cluster",
        "prop_pen",
        "prop_sphere",
        "prop_cup",
    }
)
MESH_EXTS = {".glb", ".gltf", ".obj", ".fbx"}
HDRI_EXTS = {".hdr"}
PNG_EXTS = {".png"}


def is_hand_asset(asset_id: str) -> bool:
    return asset_id == "hand_right" or asset_id.startswith("hand_")


def is_prop_asset(asset_id: str) -> bool:
    return asset_id in ("prop_pen", "prop_sphere", "prop_cup") or asset_id.startswith("prop_")


def supports_loomis_guides(asset_id: str) -> bool:
    return not (
        asset_id in NON_HEAD_LOOMIS_IDS or is_hand_asset(asset_id) or is_prop_asset(asset_id)
    )


def middle_truncate(text: str, max_chars: int = 24) -> str:
    trimmed = text.strip()
    if len(trimmed) <= max_chars or max_chars < 7:
        return trimmed
    tail_budget = max(4, min(10, int((max_chars - 1) * 0.4)))
    head_budget = max(2, max_chars - 1 - tail_budget)
    return f"{trimmed[:head_budget]}\u2026{trimmed[-tail_budget:]}"


def complementary_bounce_kelvin(key_kelvin: float) -> int:
    k = max(1800.0, min(12000.0, float(key_kelvin)))
    raw = 5500.0 + (5500.0 - k) * 0.78 if k <= 5500.0 else 5500.0 - (k - 5500.0) * 0.85
    return int(round(max(2200.0, min(10500.0, raw))))


def _kelvin_ground_hex(kelvin: float) -> str:
    sky_hex = kelvin_to_srgb_hex(kelvin)
    lin = hex_to_linear_rgb(sky_hex)
    return linear_rgb_to_hex([c * 0.25 for c in lin])


def sync_warm_key_cool_bounce(state: dict[str, Any]) -> None:
    lighting = state.setdefault("lighting", {})
    if not bool(lighting.get("warm_key_cool_bounce_lock", False)):
        return
    lights = lighting.get("lights") or []
    if not lights:
        return
    key_k = float(lights[0].get("kelvin", 5200))
    bounce_k = complementary_bounce_kelvin(key_k)
    sky_hex = kelvin_to_srgb_hex(bounce_k)
    ground_hex = _kelvin_ground_hex(bounce_k)
    hemi = lighting.setdefault("hemisphere", {})
    hemi["enabled"] = True
    hemi["sky_hex"] = sky_hex
    hemi["ground_hex"] = ground_hex
    for idx, light in enumerate(lights):
        if idx > 0 and str(light.get("kind", "")).lower() == "fill":
            light["kelvin"] = bounce_k
            light["color_mode"] = "kelvin"
            light["tint_rgb"] = [1.0, 1.0, 1.0]


def srgb_channel_to_linear(c: float) -> float:
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def linear_channel_to_srgb(c: float) -> float:
    clamped = max(0.0, min(1.0, c))
    return clamped * 12.92 if clamped <= 0.0031308 else 1.055 * (clamped ** (1.0 / 2.4)) - 0.055


def hex_to_linear_rgb(hex_str: str) -> list[float]:
    clean = hex_str.replace("#", "").strip()
    if not re.fullmatch(r"[0-9a-fA-F]{6}", clean):
        return [1.0, 1.0, 1.0]
    r = int(clean[0:2], 16) / 255.0
    g = int(clean[2:4], 16) / 255.0
    b = int(clean[4:6], 16) / 255.0
    return [srgb_channel_to_linear(r), srgb_channel_to_linear(g), srgb_channel_to_linear(b)]


def linear_rgb_to_hex(rgb: list[float] | tuple[float, float, float]) -> str:
    r = int(round(linear_channel_to_srgb(float(rgb[0])) * 255.0))
    g = int(round(linear_channel_to_srgb(float(rgb[1])) * 255.0))
    b = int(round(linear_channel_to_srgb(float(rgb[2])) * 255.0))
    return f"#{max(0, min(255, r)):02X}{max(0, min(255, g)):02X}{max(0, min(255, b)):02X}"


def kelvin_to_srgb_hex(kelvin: float) -> str:
    k = max(1800.0, min(12000.0, float(kelvin))) / 100.0
    if k <= 66.0:
        r = 255.0
        g = max(0.0, min(255.0, 99.4708 * math.log(max(1e-4, k)) - 161.1195))
        b = 0.0 if k <= 19.0 else max(0.0, min(255.0, 138.5177 * math.log(k - 10.0) - 305.0448))
    else:
        r = max(0.0, min(255.0, 329.6987 * ((k - 60.0) ** -0.1332)))
        g = max(0.0, min(255.0, 288.1221 * ((k - 60.0) ** -0.0755)))
        b = 255.0
    return f"#{int(round(r)):02X}{int(round(g)):02X}{int(round(b)):02X}"


def resolve_light_display_hex(light: dict[str, Any]) -> str:
    if light.get("color_mode") == "rgb":
        return linear_rgb_to_hex(light.get("tint_rgb") or [1.0, 1.0, 1.0])
    return kelvin_to_srgb_hex(float(light.get("kelvin", 5500)))


def friendly_light_name(light: dict[str, Any], index: int) -> str:
    kind = str(light.get("kind", "key")).lower()
    if kind == "key":
        return "Key Light"
    if kind == "fill":
        return "Fill Bounce"
    if kind == "rim":
        return "Rim Edge"
    if kind == "area":
        return "Strip Area"
    return f"Point {index + 1}"


def short_asset_label(asset_id: str) -> str:
    short_heads = {
        "model1": "Model 01",
        "model2": "Model 02",
        "model3": "Model 03",
        "model4": "Model 04",
        "model5": "Model 05",
        "hand_right": "Hand",
    }
    if asset_id in short_heads:
        return short_heads[asset_id]
    for prop in PROP_MODELS:
        if prop["id"] == asset_id:
            return prop["label"]
    for pid, label in PRIMITIVE_MODELS:
        if pid == asset_id:
            return label
    return asset_id[:16]


def short_material_label(preset_id: str) -> str:
    for m in MATERIALS:
        if m["id"] == preset_id:
            return str(m["short"])
    return "Clay"


def sanitize_asset_id(raw: str) -> str:
    out = "".join(c if (c.isascii() and (c.isalnum() or c in "_-")) else "_" for c in raw)[:128]
    return out or "imported_asset"


def default_data_dir() -> Path:
    appdata = os.environ.get("APPDATA", "").strip()
    if appdata:
        return Path(appdata) / "Heliodon"
    return Path.home() / ".heliodon"


@dataclass
class UserModelInfo:
    asset_id: str
    filename: str
    path: Path
    size_bytes: int


def user_models_dir(data_dir: Path) -> Path:
    return data_dir / "assets" / "user"


def hand_poses_dir(data_dir: Path) -> Path:
    return data_dir / "hand_poses"


def list_user_models(data_dir: Path) -> list[UserModelInfo]:
    udir = user_models_dir(data_dir)
    if not udir.is_dir():
        return []
    out: list[UserModelInfo] = []
    for entry in sorted(udir.iterdir(), key=lambda p: p.name.lower()):
        if entry.is_file() and entry.suffix.lower() in MESH_EXTS:
            out.append(
                UserModelInfo(
                    asset_id=sanitize_asset_id(entry.stem),
                    filename=entry.name,
                    path=entry,
                    size_bytes=entry.stat().st_size,
                )
            )
    return out


def stage_imported_model(src_path: Path, data_dir: Path) -> Path:
    """Copies imported mesh into `assets/user/` so it stays selectable across sessions."""
    udir = user_models_dir(data_dir)
    udir.mkdir(parents=True, exist_ok=True)
    safe_stem = sanitize_asset_id(src_path.stem)
    dest = udir / f"{safe_stem}{src_path.suffix.lower()}"
    if src_path.resolve() != dest.resolve():
        shutil.copy2(src_path, dest)
    return dest


def delete_user_model(asset_id: str, data_dir: Path) -> bool:
    for model in list_user_models(data_dir):
        if model.asset_id == asset_id:
            model.path.unlink(missing_ok=True)
            return True
    return False


@dataclass
class KritaUiPrefs:
    mode: str = "simple"
    theme: str = "dark_studio"
    detent: str = "collapsed"
    active_tab: str = "lighting"
    value_hud_visible: bool = True
    invert_orbit_x: bool = False
    live_sync_enabled: bool = False
    ref_opacity_pct: int = 100
    overlay_opacity_pct: int = 100
    overlay_click_through: bool = False
    overlay_w: int = 340
    overlay_h: int = 380
    overlay_x: int | None = None
    overlay_y: int | None = None

    @classmethod
    def load(cls, data_dir: Path) -> "KritaUiPrefs":
        path = data_dir / "krita_ui.json"
        if not path.is_file():
            return cls()
        try:
            raw = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return cls()
        mode = raw.get("mode", "simple")
        theme = raw.get("theme", "dark_studio")
        detent = raw.get("detent", "collapsed")
        active_tab = raw.get("active_tab", "lighting")
        try:
            ref_op = max(10, min(100, int(raw.get("ref_opacity_pct", 100))))
        except (TypeError, ValueError):
            ref_op = 100
        try:
            ov_w = max(220, min(760, int(raw.get("overlay_w", 340))))
        except (TypeError, ValueError):
            ov_w = 340
        try:
            ov_h = max(240, min(840, int(raw.get("overlay_h", 380))))
        except (TypeError, ValueError):
            ov_h = 380
        ov_x_raw = raw.get("overlay_x", None)
        ov_y_raw = raw.get("overlay_y", None)
        try:
            ov_x = int(ov_x_raw) if ov_x_raw is not None else None
            ov_y = int(ov_y_raw) if ov_y_raw is not None else None
        except (TypeError, ValueError):
            ov_x, ov_y = None, None
        try:
            ov_op = max(25, min(100, int(raw.get("overlay_opacity_pct", 100))))
        except (TypeError, ValueError):
            ov_op = 100
        return cls(
            mode=mode if mode in ("simple", "advanced") else "simple",
            theme=theme if theme in ("dark_studio", "editorial_light") else "dark_studio",
            detent=detent if detent in ("collapsed", "half", "expanded") else "collapsed",
            active_tab=active_tab if active_tab in ("lighting", "assets", "material", "rig", "presets") else "lighting",
            value_hud_visible=bool(raw.get("value_hud_visible", True)),
            invert_orbit_x=bool(raw.get("invert_orbit_x", False)),
            live_sync_enabled=bool(raw.get("live_sync_enabled", False)),
            ref_opacity_pct=ref_op,
            overlay_opacity_pct=ov_op,
            overlay_click_through=bool(raw.get("overlay_click_through", False)),
            overlay_w=ov_w,
            overlay_h=ov_h,
            overlay_x=ov_x,
            overlay_y=ov_y,
        )

    def save(self, data_dir: Path) -> None:
        data_dir.mkdir(parents=True, exist_ok=True)
        path = data_dir / "krita_ui.json"
        tmp = data_dir / "krita_ui.json.tmp"
        payload = {
            "schema_version": 1,
            "mode": self.mode,
            "theme": self.theme,
            "detent": self.detent,
            "active_tab": self.active_tab,
            "value_hud_visible": self.value_hud_visible,
            "invert_orbit_x": bool(self.invert_orbit_x),
            "live_sync_enabled": bool(self.live_sync_enabled),
            "ref_opacity_pct": max(10, min(100, int(self.ref_opacity_pct))),
            "overlay_opacity_pct": max(25, min(100, int(self.overlay_opacity_pct))),
            "overlay_click_through": bool(self.overlay_click_through),
            "overlay_w": max(220, min(760, int(self.overlay_w))),
            "overlay_h": max(240, min(840, int(self.overlay_h))),
            "overlay_x": self.overlay_x,
            "overlay_y": self.overlay_y,
        }
        tmp.write_text(json.dumps(payload, indent=2), encoding="utf-8")
        os.replace(tmp, path)


def export_presets_bundle_json(presets: list[dict[str, Any]], out_path: Path) -> None:
    bundle = {
        "schema_version": 1,
        "bundle_type": "heliodon_preset_bundle",
        "exported_at_ms": int(time.time() * 1000),
        "presets": presets,
    }
    tmp = out_path.with_suffix(".json.tmp")
    tmp.write_text(json.dumps(bundle, indent=2), encoding="utf-8")
    os.replace(tmp, out_path)


def import_presets_bundle_json(src_path: Path, presets_dir: Path) -> int:
    raw = json.loads(src_path.read_text(encoding="utf-8"))
    if isinstance(raw, dict) and raw.get("bundle_type") == "heliodon_preset_bundle":
        items = raw.get("presets", [])
    elif isinstance(raw, list):
        items = raw
    elif isinstance(raw, dict) and "lighting" in raw and "material" in raw:
        items = [raw]
    else:
        raise ValueError("Unsupported preset JSON format")

    presets_dir.mkdir(parents=True, exist_ok=True)
    imported = 0
    seen_ids: set[str] = set()
    for item in items:
        if not isinstance(item, dict) or "lighting" not in item or "material" not in item:
            continue
        raw_id = item.get("id")
        cand = re.sub(r"[^A-Za-z0-9_-]", "_", str(raw_id))[:64] if raw_id else ""
        if not cand or cand in seen_ids or (presets_dir / f"{cand}.json").exists():
            safe_id = str(uuid.uuid4())
        else:
            safe_id = cand
        seen_ids.add(safe_id)
        entry = {
            "schema_version": 1,
            "id": safe_id,
            "name": str(item.get("name") or "Imported Preset")[:64],
            "category": str(item.get("category") or "custom"),
            "builtin": False,
            "created_at_ms": int(item.get("created_at_ms") or time.time() * 1000),
            "updated_at_ms": int(time.time() * 1000),
            "source_app": str(item.get("source_app") or "krita_docker"),
            "asset_id": str(item.get("asset_id") or "proc_sphere"),
            "lighting": item["lighting"],
            "material": item["material"],
        }
        if "camera" in item:
            entry["camera"] = item["camera"]
        if "value_study" in item:
            entry["value_study"] = item["value_study"]
        dst = presets_dir / f"{safe_id}.json"
        tmp = presets_dir / f"{safe_id}.json.tmp"
        tmp.write_text(json.dumps(entry, indent=2), encoding="utf-8")
        os.replace(tmp, dst)
        imported += 1
    return imported


class KritaSessionBridge:
    """Loop-free, atomic-rename-safe session.json watcher consumer for Krita Docker."""

    def __init__(self, bridge: Any, data_dir: Path) -> None:
        self._bridge = bridge
        self._data_dir = Path(data_dir)
        self.session_id = str(uuid.uuid4())
        self._last_mtime_ns = -1
        self._last_size = -1
        self._last_seen_revision = 0

    @property
    def session_path(self) -> Path:
        return self._data_dir / "session.json"

    @property
    def last_seen_revision(self) -> int:
        return self._last_seen_revision

    def record_local_write(self, revision: int | None = None) -> None:
        if revision is not None:
            self._last_seen_revision = max(self._last_seen_revision, int(revision))
        try:
            st = self.session_path.stat()
            self._last_mtime_ns = int(st.st_mtime_ns)
            self._last_size = int(st.st_size)
        except OSError:
            pass

    def check_and_apply_remote(self) -> str | None:
        """Reads session.json on parent-dir change; applies only newer non-Krita revisions."""
        p = self.session_path
        try:
            st = p.stat()
        except OSError:
            return None
        mtime_ns = int(st.st_mtime_ns)
        size = int(st.st_size)
        if mtime_ns == self._last_mtime_ns and size == self._last_size:
            return None
        try:
            raw = p.read_text(encoding="utf-8")
            doc = json.loads(raw)
        except (OSError, ValueError):
            return None
        self._last_mtime_ns = mtime_ns
        self._last_size = size
        if not isinstance(doc, dict):
            return None
        meta = doc.get("sync_meta") or {}
        if not isinstance(meta, dict):
            return None
        source_app = str(meta.get("source_app", "")).strip()
        try:
            revision = int(meta.get("revision", 0))
        except (TypeError, ValueError):
            revision = 0
        if source_app == SOURCE_APP:
            self._last_seen_revision = max(self._last_seen_revision, revision)
            return None
        if revision <= self._last_seen_revision:
            return None
        try:
            applied = bool(self._bridge.session_sync_read())
        except FormCoreError:
            return None
        self._last_seen_revision = revision
        return (source_app or "desktop_pc") if applied else None


class StateMutator:
    """Applies atomic JSON patches on top of fresh `bridge.export_state()` with undo gestures."""

    def __init__(
        self,
        bridge: FormCoreBridge,
        on_local_write: Callable[[int], None] | None = None,
    ) -> None:
        self._bridge = bridge
        self._on_local_write = on_local_write

    def mutate(
        self,
        updater: Callable[[dict[str, Any]], dict[str, Any]],
        *,
        record_undo: bool = True,
    ) -> dict[str, Any]:
        current = self._bridge.export_state()
        if record_undo:
            self._bridge.begin_gesture()
        try:
            nxt = updater(current)
            meta = nxt.setdefault("sync_meta", {})
            meta["revision"] = int(meta.get("revision", 0)) + 1
            meta["updated_at_ms"] = int(time.time() * 1000)
            meta["source_app"] = SOURCE_APP
            self._bridge.apply_state(nxt)
            if meta.get("live_sync_enabled"):
                try:
                    self._bridge.session_sync_write()
                    if self._on_local_write is not None:
                        self._on_local_write(int(meta["revision"]))
                except FormCoreError:
                    pass
            return nxt
        finally:
            if record_undo:
                try:
                    self._bridge.commit_gesture()
                except FormCoreError:
                    pass

    def apply_on_current(self, updater: Callable[[dict[str, Any]], dict[str, Any]]) -> dict[str, Any]:
        """Applies patch during an open gesture (e.g. active ScrubSlider drag)."""
        return self.mutate(updater, record_undo=False)
