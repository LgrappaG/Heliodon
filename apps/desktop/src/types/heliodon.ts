export type SourceApp = "desktop_pc" | "krita_docker" | "android";
export type UiMode = "simple" | "advanced";
export type ThemeMode = "dark_studio" | "editorial_light";
export type ProjectionMode = "perspective" | "ortho";
export type HdriSource = "softbox_dome" | "north_light" | "warm_rim" | "golden_sky" | "custom";
export type LightKind = "key" | "fill" | "rim" | "area" | "point";
export type LightColorMode = "kelvin" | "rgb";
export type GoboMode = "off" | "window" | "blinds" | "foliage" | "arch" | "custom";
export type MaterialPreset =
  | "matte_clay"
  | "skin_sss"
  | "metallic"
  | "fresnel"
  | "toon"
  | "hair"
  | "cloth"
  | "ceramic"
  | "matcap"
  | "custom";
export type TonemapMode = "neutral" | "agx";
export type ValueMode =
  | "off"
  | "rec709"
  | "oklab"
  | "notan_2t"
  | "notan_3t"
  | "notan_5t"
  | "silhouette";
export type PerspectiveGridMode = "off" | "horizon" | "grid_1p" | "grid_2p";
export type RefViewMode = "off" | "underlay" | "overlay" | "diptych";

export interface GuidesState {
  loomis_guides_enabled: boolean;
  loomis_offset_y: number;
  loomis_scale: number;
  perspective_grid_mode: PerspectiveGridMode;
  grid_opacity: number;
}

export interface ReferencePhotoState {
  view_mode: RefViewMode;
  opacity: number;
  split_pos: number;
  filter_enabled: boolean;
  lock_pan_zoom: boolean;
  pan_xy: [number, number];
  zoom: number;
  light_is_rim: boolean;
}

export interface RefLightAnalysis {
  key_color_srgb: [number, number, number];
  key_kelvin: number;
  key_intensity: number;
  fill_color_srgb: [number, number, number];
  fill_kelvin: number;
  fill_intensity: number;
  ambient_color_srgb: [number, number, number];
  ambient_intensity: number;
  notan_threshold_bias: number;
  confidence: number;
}

export interface KeyAngleEstimate {
  azimuthDeg: number;
  elevationDeg: number;
}

export interface ViewportRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Euler3 {
  yaw: number;
  pitch: number;
  roll: number;
}

export type HandFingerIndex = 0 | 1 | 2 | 3 | 4;
export type HandPartSelection = "wrist" | HandFingerIndex;
export type HandPresetId =
  | "relaxed"
  | "open"
  | "fist"
  | "point"
  | "pinch"
  | "peace"
  | "grasp"
  | "cup";

export interface FingerPoseOverride {
  curl: number;
  splay: number;
  twist: number;
  mcp_deg: number;
  pip_deg: number;
  dip_deg: number;
  pinned: boolean;
}

export interface HandPoseState {
  curl: number;
  spread: number;
  thumb_opposition: number;
  palm_cup: number;
  wrist_tilt: number;
  wrist_turn: number;
  wrist_roll: number;
  mirror_left: boolean;
  fingers: [
    FingerPoseOverride,
    FingerPoseOverride,
    FingerPoseOverride,
    FingerPoseOverride,
    FingerPoseOverride,
  ];
  anatomical_limits: boolean;
}

export interface ProjectedFingerCapsule {
  finger: HandFingerIndex;
  points: Array<[number, number]>;
  depth: number;
}

export interface ThumbIkDragResponse {
  stateJson: string;
  tipScreen: [number, number];
  targetScreen: [number, number];
  tipViewDepth: number;
  snappedFinger: HandFingerIndex | null;
  reachError: number;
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
    hand_pose: HandPoseState;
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
    gobo_mode: GoboMode;
    gobo_scale: number;
    gobo_rotation_deg: number;
    gobo_softness: number;
    gobo_asset_id: string | null;
    warm_key_cool_bounce_lock: boolean;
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
    toon_steps: number;
    toon_hardness: number;
    matcap_preset_id: number;
    matcap_asset_id: string | null;
    hair_anisotropy: number;
    cloth_sheen: number;
    ceramic_clearcoat: number;
  };
  value_study: {
    tonemap: TonemapMode;
    value_mode: ValueMode;
    notan_threshold_bias: number;
    terminator_enabled: boolean;
    terminator_color_hex: string;
    squint_enabled: boolean;
    squint_amount: number;
    form_vs_cast_shadow_mode: boolean;
  };
  canvas_sample: {
    active: boolean;
    auto_apply: boolean;
    key_hex: string;
    mid_hex: string;
    shadow_hex: string;
    estimated_kelvin: number;
  };
  guides: GuidesState;
  reference: ReferencePhotoState;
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
  hand_pose?: HandPoseState;
}

export const HAND_PRESETS: ReadonlyArray<{ id: HandPresetId; label: string }> = [
  { id: "relaxed", label: "Relaxed" },
  { id: "open", label: "Open" },
  { id: "fist", label: "Fist" },
  { id: "point", label: "Point" },
  { id: "pinch", label: "Pinch" },
  { id: "peace", label: "Peace" },
  { id: "grasp", label: "Grasp" },
  { id: "cup", label: "Cup" },
];

export function isHandAsset(assetId: string): boolean {
  return assetId === "hand_right" || assetId.startsWith("hand_");
}

const NON_HEAD_LOOMIS_IDS = new Set([
  "hand_right",
  "proc_box",
  "proc_cylinder",
  "proc_cone",
  "proc_torus",
  "proc_cluster",
]);

export function supportsLoomisGuides(assetId: string): boolean {
  return !NON_HEAD_LOOMIS_IDS.has(assetId) && !assetId.startsWith("hand_");
}

export function computeViewport3dRect(
  viewW: number,
  viewH: number,
  refViewMode: RefViewMode,
  splitPos: number,
  hasRefPhoto = true
): ViewportRect {
  const w = Math.max(1, Math.round(viewW));
  const h = Math.max(1, Math.round(viewH));
  if (hasRefPhoto && refViewMode === "diptych" && w >= 2) {
    const clampedSplit = Number.isFinite(splitPos)
      ? Math.max(0.2, Math.min(0.8, splitPos))
      : 0.5;
    const x0 = Math.max(1, Math.min(w - 1, Math.round(clampedSplit * w)));
    return {
      x: x0,
      y: 0,
      w: Math.max(1, w - x0),
      h,
    };
  }
  return { x: 0, y: 0, w, h };
}

export function createDefaultGuidesState(): GuidesState {
  return {
    loomis_guides_enabled: false,
    loomis_offset_y: 0.0,
    loomis_scale: 1.0,
    perspective_grid_mode: "off",
    grid_opacity: 0.28,
  };
}

export function createDefaultReferenceState(): ReferencePhotoState {
  return {
    view_mode: "off",
    opacity: 0.5,
    split_pos: 0.5,
    filter_enabled: false,
    lock_pan_zoom: true,
    pan_xy: [0.0, 0.0],
    zoom: 1.0,
    light_is_rim: false,
  };
}

export function createDefaultFingerOverride(): FingerPoseOverride {
  return {
    curl: 0,
    splay: 0,
    twist: 0,
    mcp_deg: 0,
    pip_deg: 0,
    dip_deg: 0,
    pinned: false,
  };
}

export function createDefaultHandPose(): HandPoseState {
  return {
    curl: 0,
    spread: 0,
    thumb_opposition: 0,
    palm_cup: 0,
    wrist_tilt: 0,
    wrist_turn: 0,
    wrist_roll: 0,
    mirror_left: false,
    fingers: [
      createDefaultFingerOverride(),
      createDefaultFingerOverride(),
      createDefaultFingerOverride(),
      createDefaultFingerOverride(),
      createDefaultFingerOverride(),
    ],
    anatomical_limits: true,
  };
}

export function normalizeHandPose(raw?: Partial<HandPoseState> | null): HandPoseState {
  const def = createDefaultHandPose();
  if (!raw) return def;
  const rawFingers = Array.isArray(raw.fingers) ? raw.fingers : [];
  const fingers = [0, 1, 2, 3, 4].map((idx) => ({
    ...createDefaultFingerOverride(),
    ...(rawFingers[idx] ?? {}),
  })) as HandPoseState["fingers"];
  return {
    ...def,
    ...raw,
    mirror_left: raw.mirror_left ?? false,
    anatomical_limits: raw.anatomical_limits ?? true,
    fingers,
  };
}

export function resetHandPoseLocal(pose: HandPoseState): HandPoseState {
  return {
    ...createDefaultHandPose(),
    mirror_left: pose.mirror_left,
    anatomical_limits: pose.anatomical_limits,
  };
}

export function applyHandPresetLocal(pose: HandPoseState, presetId: HandPresetId): HandPoseState {
  const next = resetHandPoseLocal(pose);
  switch (presetId) {
    case "relaxed":
      next.curl = 0.14;
      next.spread = 0.06;
      next.thumb_opposition = 0.2;
      next.palm_cup = 0.12;
      next.wrist_tilt = -4;
      break;
    case "open":
      next.curl = 0;
      next.spread = 0.65;
      next.thumb_opposition = 0;
      next.fingers[0].splay = 10;
      next.fingers[0].mcp_deg = -6;
      for (let fi = 1; fi < 5; fi++) {
        next.fingers[fi].mcp_deg = -12;
        next.fingers[fi].pip_deg = -12;
        next.fingers[fi].dip_deg = -8;
      }
      break;
    case "fist":
      next.curl = 0.96;
      next.spread = -0.08;
      next.thumb_opposition = 0.5;
      next.palm_cup = 0.35;
      next.fingers[0].mcp_deg = 0;
      next.fingers[0].splay = -2;
      next.fingers[0].twist = -4;
      next.fingers[0].pip_deg = 24;
      next.fingers[0].dip_deg = 10;
      break;
    case "point":
      next.curl = 0.92;
      next.spread = -0.05;
      next.thumb_opposition = 0.48;
      next.palm_cup = 0.3;
      next.fingers[0].mcp_deg = 0;
      next.fingers[0].splay = -2;
      next.fingers[0].twist = -4;
      next.fingers[0].pip_deg = 24;
      next.fingers[0].dip_deg = 10;
      next.fingers[1].curl = -0.98;
      next.fingers[1].mcp_deg = -10;
      next.fingers[1].pip_deg = -10;
      next.fingers[1].dip_deg = -6;
      next.fingers[1].splay = 3;
      break;
    case "pinch":
      next.curl = 0.16;
      next.spread = 0.12;
      next.thumb_opposition = 0.8;
      next.palm_cup = 0.22;
      next.fingers[0].mcp_deg = 14;
      next.fingers[0].splay = 4;
      next.fingers[0].twist = 10;
      next.fingers[0].pip_deg = 14;
      next.fingers[0].dip_deg = 28;
      next.fingers[1].curl = 0.24;
      next.fingers[1].splay = -6;
      next.fingers[1].pip_deg = 10;
      next.fingers[1].dip_deg = 14;
      break;
    case "peace":
      next.curl = 0.92;
      next.spread = 0;
      next.thumb_opposition = 0.64;
      next.palm_cup = 0.32;
      next.fingers[0].mcp_deg = 6;
      next.fingers[0].splay = -4;
      next.fingers[0].twist = -4;
      next.fingers[0].pip_deg = 30;
      next.fingers[0].dip_deg = 12;
      next.fingers[1].curl = -0.98;
      next.fingers[1].mcp_deg = -10;
      next.fingers[1].pip_deg = -10;
      next.fingers[1].dip_deg = -6;
      next.fingers[1].splay = 11;
      next.fingers[2].curl = -0.98;
      next.fingers[2].mcp_deg = -10;
      next.fingers[2].pip_deg = -10;
      next.fingers[2].dip_deg = -6;
      next.fingers[2].splay = -9;
      break;
    case "grasp":
      next.curl = 0.52;
      next.spread = 0.14;
      next.thumb_opposition = 0.64;
      next.palm_cup = 0.4;
      next.wrist_tilt = 6;
      next.fingers[0].mcp_deg = 8;
      next.fingers[0].splay = 4;
      next.fingers[0].twist = 4;
      next.fingers[0].pip_deg = 8;
      next.fingers[0].dip_deg = 12;
      break;
    case "cup":
      next.curl = 0.34;
      next.spread = -0.24;
      next.thumb_opposition = 0.38;
      next.palm_cup = 0.92;
      next.wrist_tilt = 8;
      next.fingers[0].mcp_deg = 4;
      next.fingers[0].splay = 0;
      next.fingers[0].pip_deg = 4;
      next.fingers[0].dip_deg = 6;
      break;
  }
  return next;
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
      hand_pose: createDefaultHandPose(),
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
      gobo_mode: "off",
      gobo_scale: 1.0,
      gobo_rotation_deg: 0.0,
      gobo_softness: 0.25,
      gobo_asset_id: null,
      warm_key_cool_bounce_lock: false,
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
      toon_steps: 3,
      toon_hardness: 0.85,
      matcap_preset_id: 0,
      matcap_asset_id: null,
      hair_anisotropy: 0.72,
      cloth_sheen: 0.65,
      ceramic_clearcoat: 0.85,
    },
    value_study: {
      tonemap: "agx",
      value_mode: "off",
      notan_threshold_bias: 0.0,
      terminator_enabled: false,
      terminator_color_hex: "#4F7DF8",
      squint_enabled: false,
      squint_amount: 0.65,
      form_vs_cast_shadow_mode: false,
    },
    canvas_sample: {
      active: false,
      auto_apply: true,
      key_hex: "#E6DFD5",
      mid_hex: "#8A8279",
      shadow_hex: "#2B2C33",
      estimated_kelvin: 5500,
    },
    guides: createDefaultGuidesState(),
    reference: createDefaultReferenceState(),
  };
}

export function normalizeLegacyState(raw: HeliodonState): HeliodonState {
  const def = createDefaultState();
  const rawPan = (raw as Partial<HeliodonState>).reference?.pan_xy;
  const panXy: [number, number] =
    Array.isArray(rawPan) &&
    rawPan.length === 2 &&
    Number.isFinite(rawPan[0]) &&
    Number.isFinite(rawPan[1])
      ? [rawPan[0], rawPan[1]]
      : [...def.reference.pan_xy];
  return {
    ...def,
    ...raw,
    sync_meta: { ...def.sync_meta, ...raw.sync_meta },
    ui: {
      ...def.ui,
      ...raw.ui,
      gizmos_auto_hide: raw.ui?.gizmos_auto_hide ?? false,
    },
    asset: {
      ...def.asset,
      ...raw.asset,
      hand_pose: normalizeHandPose(raw.asset?.hand_pose),
    },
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
      gobo_mode: raw.lighting?.gobo_mode ?? def.lighting.gobo_mode,
      gobo_scale: raw.lighting?.gobo_scale ?? def.lighting.gobo_scale,
      gobo_rotation_deg: raw.lighting?.gobo_rotation_deg ?? def.lighting.gobo_rotation_deg,
      gobo_softness: raw.lighting?.gobo_softness ?? def.lighting.gobo_softness,
      gobo_asset_id: raw.lighting?.gobo_asset_id ?? def.lighting.gobo_asset_id,
      warm_key_cool_bounce_lock:
        raw.lighting?.warm_key_cool_bounce_lock ?? def.lighting.warm_key_cool_bounce_lock,
    },
    material: {
      ...def.material,
      ...raw.material,
      toon_steps: raw.material?.toon_steps ?? def.material.toon_steps,
      toon_hardness: raw.material?.toon_hardness ?? def.material.toon_hardness,
      matcap_preset_id: raw.material?.matcap_preset_id ?? def.material.matcap_preset_id,
      matcap_asset_id: raw.material?.matcap_asset_id ?? def.material.matcap_asset_id,
      hair_anisotropy: raw.material?.hair_anisotropy ?? def.material.hair_anisotropy,
      cloth_sheen: raw.material?.cloth_sheen ?? def.material.cloth_sheen,
      ceramic_clearcoat: raw.material?.ceramic_clearcoat ?? def.material.ceramic_clearcoat,
    },
    value_study: {
      ...def.value_study,
      ...raw.value_study,
      form_vs_cast_shadow_mode:
        raw.value_study?.form_vs_cast_shadow_mode ?? def.value_study.form_vs_cast_shadow_mode,
    },
    canvas_sample: { ...def.canvas_sample, ...raw.canvas_sample },
    guides: {
      ...def.guides,
      ...(raw as Partial<HeliodonState>).guides,
    },
    reference: {
      ...def.reference,
      ...(raw as Partial<HeliodonState>).reference,
      pan_xy: panXy,
    },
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
