export type SourceApp = "desktop_pc" | "krita_docker" | "android";
export type UiMode = "simple" | "advanced";
export type ThemeMode = "dark_studio" | "editorial_light";
export type ProjectionMode = "perspective" | "ortho";
export type HdriSource = "softbox_dome" | "north_light" | "warm_rim" | "golden_sky" | "custom";
export type LightKind = "key" | "fill" | "rim" | "area" | "point";
export type LightColorMode = "kelvin" | "rgb";
export type MaterialPreset = "matte_clay" | "skin_sss" | "metallic" | "fresnel" | "custom";
export type TonemapMode = "neutral" | "agx";
export type ValueMode =
  | "off"
  | "rec709"
  | "oklab"
  | "notan_2t"
  | "notan_3t"
  | "notan_5t"
  | "silhouette";

export interface Euler3 {
  yaw: number;
  pitch: number;
  roll: number;
}

export interface CameraSlot {
  yaw_deg: number;
  pitch_deg: number;
  distance: number;
  target: [number, number, number];
  projection: ProjectionMode;
  focal_length_mm: 24 | 35 | 50 | 85 | 135;
}

export interface HemisphereBounceState {
  enabled: boolean;
  sky_hex: string;
  ground_hex: string;
  intensity: number;
}

export interface ShadowBlockerState {
  enabled: boolean;
  azimuth_deg: number;
  elevation_deg: number;
  size: number;
}

export interface LightEntry {
  id: string;
  kind: LightKind;
  azimuth_deg: number;
  elevation_deg: number;
  distance: number;
  intensity: number;
  kelvin: number;
  color_mode?: LightColorMode;
  tint_rgb: [number, number, number];
  area_size: [number, number];
  enabled: boolean;
  muted: boolean;
  solo: boolean;
  casts_shadow: boolean;
}

export interface HeliodonState {
  schema_version: 1;
  sync_meta: {
    session_id: string;
    revision: number;
    updated_at_ms: number;
    source_app: SourceApp;
    live_sync_enabled: boolean;
  };
  ui: {
    mode: UiMode;
    theme: ThemeMode;
    calibrated_gray_backdrop: boolean;
    calibrated_gray_frame: boolean;
    gizmos_visible: boolean;
    gizmos_auto_hide: boolean;
  };
  asset: {
    asset_id: string;
    turntable_deg: Euler3;
    rig_pose_deg: {
      head: Euler3;
      neck: Euler3;
      eye_l: Euler3;
      eye_r: Euler3;
      shoulder_l: Euler3;
      shoulder_r: Euler3;
    };
    ground_plane_enabled: boolean;
  };
  camera: {
    yaw_deg: number;
    pitch_deg: number;
    distance: number;
    target: [number, number, number];
    projection: ProjectionMode;
    focal_length_mm: 24 | 35 | 50 | 85 | 135;
    locked: boolean;
    flip_h: boolean;
    slots: [CameraSlot | null, CameraSlot | null, CameraSlot | null];
  };
  lighting: {
    exposure_ev: number;
    active_preset_id: string | null;
    hdri: {
      source: HdriSource;
      custom_path: string | null;
      rotation_deg: number;
      intensity: number;
    };
    lights: LightEntry[];
    hemisphere: HemisphereBounceState;
    shadow_blocker: ShadowBlockerState;
  };
  material: {
    preset: MaterialPreset;
    albedo_srgb: string;
    roughness: number;
    metallic: number;
    sss_weight: number;
    fresnel_rim_weight: number;
    planar_shading: boolean;
    sss_scatter_hex: string;
  };
  value_study: {
    tonemap: TonemapMode;
    value_mode: ValueMode;
    notan_threshold_bias: number;
    terminator_enabled: boolean;
    terminator_color_hex: string;
    squint_enabled: boolean;
    squint_amount: number;
  };
  canvas_sample: {
    active: boolean;
    auto_apply: boolean;
    key_hex: string;
    mid_hex: string;
    shadow_hex: string;
    estimated_kelvin: number;
  };
}

export interface PickedPixel {
  r: number;
  g: number;
  b: number;
  a: number;
  oklabLPct: number;
  hDeg: number;
  sPct: number;
  lPct: number;
  hex: string;
  valid: boolean;
}

export interface GizmoHoverInfo {
  hoveredLightIdx: number;
  selectedLightIdx: number;
  draggingLightIdx: number;
  kind: number;
  kelvin: number;
  intensityPct: number;
  screenX: number;
  screenY: number;
  occluded: boolean;
  visible: boolean;
}

export interface GizmoActionResult {
  changed: boolean;
  hitLight: number;
  animating: boolean;
  hit: boolean;
  stateJson: string | null;
  hoverInfo: GizmoHoverInfo;
}

export interface MeshOptimizationReport {
  original_verts: number;
  original_tris: number;
  final_verts: number;
  final_tris: number;
  was_decimated: boolean;
}

export interface UserModelInfo {
  assetId: string;
  filename: string;
  ext: string;
  sizeBytes: number;
}

export interface ProjectedGizmoPoint {
  idx: number;
  x: number;
  y: number;
  depth: number;
}

export interface PresetFile {
  schema_version: 1;
  id: string;
  name: string;
  category: "classic" | "portrait" | "dramatic" | "custom";
  builtin: boolean;
  created_at_ms: number;
  updated_at_ms: number;
  source_app: SourceApp | "builtin";
  asset_id: string;
  lighting: HeliodonState["lighting"];
  material: HeliodonState["material"];
  camera?: HeliodonState["camera"];
  value_study?: HeliodonState["value_study"];
}

export function createDefaultState(): HeliodonState {
  return {
    schema_version: 1,
    sync_meta: {
      session_id: "00000000-0000-4000-8000-000000000001",
      revision: 0,
      updated_at_ms: 0,
      source_app: "desktop_pc",
      live_sync_enabled: false,
    },
    ui: {
      mode: "simple",
      theme: "dark_studio",
      calibrated_gray_backdrop: false,
      calibrated_gray_frame: false,
      gizmos_visible: true,
      gizmos_auto_hide: false,
    },
    asset: {
      asset_id: "proc_sphere",
      turntable_deg: { yaw: 0, pitch: 0, roll: 0 },
      rig_pose_deg: {
        head: { yaw: 0, pitch: 0, roll: 0 },
        neck: { yaw: 0, pitch: 0, roll: 0 },
        eye_l: { yaw: 0, pitch: 0, roll: 0 },
        eye_r: { yaw: 0, pitch: 0, roll: 0 },
        shoulder_l: { yaw: 0, pitch: 0, roll: 0 },
        shoulder_r: { yaw: 0, pitch: 0, roll: 0 },
      },
      ground_plane_enabled: false,
    },
    camera: {
      yaw_deg: 0,
      pitch_deg: 0,
      distance: 5.2,
      target: [0, 0, 0],
      projection: "perspective",
      focal_length_mm: 85,
      locked: false,
      flip_h: false,
      slots: [null, null, null],
    },
    lighting: {
      exposure_ev: 0.0,
      active_preset_id: "classic_rembrandt",
      hdri: {
        source: "north_light",
        custom_path: null,
        rotation_deg: 0,
        intensity: 0.35,
      },
      lights: [
        {
          id: "key_1",
          kind: "key",
          azimuth_deg: 45,
          elevation_deg: 42,
          distance: 2.5,
          intensity: 2.8,
          kelvin: 5200,
          color_mode: "kelvin",
          tint_rgb: [1, 1, 1],
          area_size: [1.2, 1.2],
          enabled: true,
          muted: false,
          solo: false,
          casts_shadow: true,
        },
      ],
      hemisphere: {
        enabled: false,
        sky_hex: "#85ADFF",
        ground_hex: "#4A3A2E",
        intensity: 0.45,
      },
      shadow_blocker: {
        enabled: false,
        azimuth_deg: 25,
        elevation_deg: 65,
        size: 0.85,
      },
    },
    material: {
      preset: "matte_clay",
      albedo_srgb: "#C4B9AD",
      roughness: 0.88,
      metallic: 0.0,
      sss_weight: 0.0,
      fresnel_rim_weight: 0.0,
      planar_shading: false,
      sss_scatter_hex: "#FF3B1F",
    },
    value_study: {
      tonemap: "agx",
      value_mode: "off",
      notan_threshold_bias: 0.0,
      terminator_enabled: false,
      terminator_color_hex: "#4F7DF8",
      squint_enabled: false,
      squint_amount: 0.65,
    },
    canvas_sample: {
      active: false,
      auto_apply: true,
      key_hex: "#E6DFD5",
      mid_hex: "#8A8279",
      shadow_hex: "#2B2C33",
      estimated_kelvin: 5500,
    },
  };
}

export function normalizeLegacyState(raw: HeliodonState): HeliodonState {
  const def = createDefaultState();
  return {
    ...def,
    ...raw,
    sync_meta: { ...def.sync_meta, ...raw.sync_meta },
    ui: {
      ...def.ui,
      ...raw.ui,
      gizmos_auto_hide: raw.ui?.gizmos_auto_hide ?? false,
    },
    asset: { ...def.asset, ...raw.asset },
    camera: {
      ...def.camera,
      ...raw.camera,
      slots: raw.camera?.slots ?? def.camera.slots,
    },
    lighting: {
      ...def.lighting,
      ...raw.lighting,
      hdri: { ...def.lighting.hdri, ...raw.lighting?.hdri },
      hemisphere: { ...def.lighting.hemisphere, ...raw.lighting?.hemisphere },
      shadow_blocker: { ...def.lighting.shadow_blocker, ...raw.lighting?.shadow_blocker },
    },
    material: { ...def.material, ...raw.material },
    value_study: { ...def.value_study, ...raw.value_study },
    canvas_sample: { ...def.canvas_sample, ...raw.canvas_sample },
  };
}

export function wrapAzimuthDeg(deg: number): number {
  const shifted = ((deg + 180) % 360 + 360) % 360 - 180;
  return Number(shifted.toFixed(2));
}

export function updateLightById(
  state: HeliodonState,
  lightId: string,
  patch: Partial<LightEntry>
): HeliodonState {
  return {
    ...state,
    lighting: {
      ...state.lighting,
      active_preset_id: null,
      lights: state.lighting.lights.map((l) =>
        l.id === lightId ? { ...l, ...patch } : l
      ),
    },
  };
}

export function orbitLightById(
  state: HeliodonState,
  lightId: string,
  deltaAzDeg: number,
  deltaElDeg: number
): HeliodonState {
  if (!Number.isFinite(deltaAzDeg) || !Number.isFinite(deltaElDeg)) {
    return state;
  }
  return {
    ...state,
    lighting: {
      ...state.lighting,
      active_preset_id: null,
      lights: state.lighting.lights.map((l) =>
        l.id === lightId
          ? {
              ...l,
              azimuth_deg: wrapAzimuthDeg(l.azimuth_deg + deltaAzDeg),
              elevation_deg: Math.max(-90, Math.min(90, l.elevation_deg + deltaElDeg)),
            }
          : l
      ),
    },
  };
}
