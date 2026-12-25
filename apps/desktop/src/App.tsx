import React, { useCallback, useEffect, useRef, useState } from "react";
import { InspectorPanel, type InspectorTab } from "./components/InspectorPanel";
import type { HandRigSubTab, HoldingPropOption } from "./components/HandPoseSection";
import { SettingsModal } from "./components/SettingsModal";
import { StudioTooltipProvider } from "./components/StudioTooltip";
import {
  ViewportCanvas,
  type CameraAnglePreset,
  type FingerDragVisual,
  type ViewportPointerDownResult,
} from "./components/ViewportCanvas";
import {
  arcballRotateLightDir,
  directSphereLightDir,
  dirToSpherical,
  drawAnalyticalFallback,
  effectiveOrbitRadius,
  hitTestFallbackSlot,
  hitTestFallbackTransformAxis,
  pickPixelFromCanvas,
  pickPixelFromRgbaBuffer,
  projectLightToGizmo,
  sphericalToDir,
  type FallbackGizmoVisual,
} from "./lib/fallbackRenderer";
import { computeCameraOrbitDeltaDeg } from "./lib/orbitMath";
import {
  createDefaultSettings,
  createDefaultShortcuts,
  loadAppSettings,
  matchesShortcut,
  saveAppSettings,
  type AppSettings,
  type RenderResolutionCap,
  type ShortcutAction,
} from "./lib/settings";
import {
  applyWarmKeyCoolBounce,
  triggerThemeSwitchFreeze,
} from "./lib/uiHelpers";
import {
  analyzeRefPhotoLighting,
  clearGoboPng,
  clearMatcapPng,
  clearRefPhoto,
  clearSlotNative,
  copyContactSheetToClipboard,
  copyPngToClipboard,
  decodeImageFileToRgba8,
  deleteCustomHandPose,
  deletePreset,
  deleteUserModel,
  estimateKeyFromRefPins,
  exportContactSheetPngBytes,
  exportPngBytes,
  exportPresetsBundleJson,
  importGoboPngBytes,
  importHdriBytes,
  importMatcapPngBytes,
  importMeshBytes,
  isTauriRuntime,
  listCustomHandPoses,
  listPresets,
  listUserModels,
  listenAtelierBridgeSync,
  loadPreset,
  loadRefPhotoRgba8,
  loadSlotBuiltinAsset,
  nativeGizmoPointerDown,
  nativeGizmoPointerEnter,
  nativeGizmoPointerLeave,
  nativeGizmoPointerMove,
  nativeGizmoPointerUp,
  nativeGizmoScrollIntensity,
  nativeGizmoTickFade,
  nativeViewportOverlays,
  parseImportedPresetsJson,
  parsePngStateBytes,
  pickSceneSlotNative,
  renderNativePreviewRgba8,
  saveCustomHandPose,
  savePresetAtomic,
  setAtelierBridgeEnabled,
  setRenderQuality,
  setWindowAlwaysOnTop,
  setWindowCompactMode,
  setWindowOpacity as setNativeWindowOpacity,
  solveThumbIkDrag,
  startWindowDrag,
  startWindowResizeSE,
  transformDragBeginNative,
  transformDragEndNative,
  transformDragMoveNative,
  trimIdleMemory,
  writeSessionSync,
  type DecodedRefImage,
} from "./lib/tauriBridge";
import {
  applyHandPresetLocal,
  computeViewport3dRect,
  createDefaultState,
  createEmptySceneSlot,
  findHandHostSlot,
  isHandAsset,
  isPropAsset,
  materializeSceneSlots,
  normalizeLegacyState,
  PROP_MODELS,
  resetHandPoseLocal,
  resolveSceneSlots,
  slotShortLabel,
  syncSlot0ToLegacyAsset,
  updateLightById,
  type CustomHandPoseSummary,
  type GizmoHoverInfo,
  type GuidesState,
  type HandFingerIndex,
  type HandPartSelection,
  type HandPoseState,
  type HandPresetId,
  type HandSocketKind,
  type HeliodonState,
  type LightEntry,
  type LightKind,
  type MaterialPreset,
  type MeshOptimizationReport,
  type PickedPixel,
  type PresetFile,
  type ProjectedFingerCapsule,
  type ProjectedGizmoPoint,
  type ReferencePhotoState,
  type SceneSlotState,
  type ThemeMode,
  type TransformToolMode,
  type UserModelInfo,
  type ValueMode,
} from "./types/heliodon";

const CLASSIC_KEY_RIG: Readonly<
  Record<
    string,
    { azimuth_deg: number; elevation_deg: number; intensity: number; kelvin: number }
  >
> = {
  classic_rembrandt: { azimuth_deg: 45, elevation_deg: 42, intensity: 2.8, kelvin: 5200 },
  classic_loop: { azimuth_deg: 32, elevation_deg: 28, intensity: 2.6, kelvin: 5500 },
  classic_split: { azimuth_deg: 88, elevation_deg: 8, intensity: 3.0, kelvin: 4800 },
  classic_butterfly: { azimuth_deg: 0, elevation_deg: 50, intensity: 2.7, kelvin: 5500 },
  classic_rim_drama: { azimuth_deg: -140, elevation_deg: 26, intensity: 3.4, kelvin: 6400 },
};

const MATERIAL_DEFAULTS: Readonly<
  Record<
    MaterialPreset,
    { roughness: number; metallic: number; sss_weight: number; fresnel_rim_weight: number }
  >
> = {
  matte_clay: { roughness: 0.88, metallic: 0.0, sss_weight: 0.0, fresnel_rim_weight: 0.0 },
  skin_sss: { roughness: 0.44, metallic: 0.0, sss_weight: 0.85, fresnel_rim_weight: 0.18 },
  metallic: { roughness: 0.24, metallic: 0.92, sss_weight: 0.0, fresnel_rim_weight: 0.12 },
  fresnel: { roughness: 0.5, metallic: 0.0, sss_weight: 0.0, fresnel_rim_weight: 0.9 },
  toon: { roughness: 0.72, metallic: 0.0, sss_weight: 0.0, fresnel_rim_weight: 0.0 },
  hair: { roughness: 0.34, metallic: 0.0, sss_weight: 0.0, fresnel_rim_weight: 0.15 },
  cloth: { roughness: 0.82, metallic: 0.0, sss_weight: 0.0, fresnel_rim_weight: 0.08 },
  ceramic: { roughness: 0.28, metallic: 0.0, sss_weight: 0.0, fresnel_rim_weight: 0.12 },
  matcap: { roughness: 0.5, metallic: 0.0, sss_weight: 0.0, fresnel_rim_weight: 0.0 },
  custom: { roughness: 0.55, metallic: 0.0, sss_weight: 0.0, fresnel_rim_weight: 0.15 },
};

const FOCAL_CYCLE: ReadonlyArray<24 | 35 | 50 | 85 | 135> = [24, 35, 50, 85, 135];
const MAX_UNDO_STEPS = 40;

const KIND_CODES: Readonly<Record<LightKind, number>> = {
  key: 0,
  fill: 1,
  rim: 2,
  area: 3,
  point: 4,
};

interface PendingMoveArgs {
  xLogical: number;
  yLogical: number;
  viewW: number;
  viewH: number;
  shiftHeld: boolean;
  altHeld: boolean;
  ctrlHeld: boolean;
}

const IDLE_TRIM_DELAY_MS = 12_000;

function computeRenderDimensions(
  cssW: number,
  cssH: number,
  cap: RenderResolutionCap,
  highQuality: boolean
): { targetW: number; targetH: number; dpr: number } {
  const safeW = Math.max(64, cssW || 640);
  const safeH = Math.max(64, cssH || 480);
  const rawDpr = window.devicePixelRatio || 1;
  const maxDpr = highQuality || cap >= 4096 ? 2 : 1.5;
  const baseDpr = Math.max(1, Math.min(maxDpr, rawDpr));

  let targetW = Math.max(64, Math.floor(safeW * baseDpr));
  let targetH = Math.max(64, Math.floor(safeH * baseDpr));
  const maxEdge = Math.max(targetW, targetH);
  if (maxEdge > cap) {
    const scale = cap / maxEdge;
    targetW = Math.max(64, Math.floor(targetW * scale));
    targetH = Math.max(64, Math.floor(targetH * scale));
  }
  const effectiveDpr = Math.max(1, Math.min(4, targetW / safeW));
  return { targetW, targetH, dpr: effectiveDpr };
}

function bumpState(prev: HeliodonState, next: HeliodonState): HeliodonState {
  return {
    ...next,
    sync_meta: {
      ...next.sync_meta,
      revision: prev.sync_meta.revision + 1,
      updated_at_ms: Date.now(),
      source_app: "desktop_pc",
    },
  };
}

function clampVal(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}

function hoverInfoEqual(a: GizmoHoverInfo | null, b: GizmoHoverInfo | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  if (
    a.hoveredLightIdx !== b.hoveredLightIdx ||
    a.selectedLightIdx !== b.selectedLightIdx ||
    a.draggingLightIdx !== b.draggingLightIdx ||
    a.kind !== b.kind ||
    a.kelvin !== b.kelvin ||
    a.intensityPct !== b.intensityPct ||
    a.occluded !== b.occluded ||
    a.visible !== b.visible
  ) {
    return false;
  }
  if (a.hoveredLightIdx < 0 && a.draggingLightIdx < 0) {
    return true;
  }
  return Math.abs(a.screenX - b.screenX) < 0.5 && Math.abs(a.screenY - b.screenY) < 0.5;
}

const QUICK_CAMERA_ANGLES: Readonly<
  Record<CameraAnglePreset, { yaw_deg: number; pitch_deg: number; label: string }>
> = {
  front: { yaw_deg: 0, pitch_deg: 0, label: "Front" },
  three_quarter: { yaw_deg: 32, pitch_deg: 10, label: "3/4" },
  left: { yaw_deg: -90, pitch_deg: 0, label: "Left" },
  right: { yaw_deg: 90, pitch_deg: 0, label: "Right" },
  top: { yaw_deg: 0, pitch_deg: 75, label: "Top" },
  low: { yaw_deg: 0, pitch_deg: -30, label: "Low" },
};

function applyHandParamLocal(
  pose: HandPoseState,
  param: string,
  value: number,
  finger: HandFingerIndex | null = null
): HandPoseState {
  if (!Number.isFinite(value)) return pose;
  const lim = pose.anatomical_limits;
  if (finger === null) {
    switch (param) {
      case "curl":
        return { ...pose, curl: clampVal(value, lim ? 0 : -1.5, lim ? 1 : 2.0) };
      case "spread":
        return { ...pose, spread: clampVal(value, lim ? -1 : -2.5, lim ? 1 : 2.5) };
      case "thumb_opposition":
        return { ...pose, thumb_opposition: clampVal(value, lim ? 0 : -1.5, lim ? 1 : 2.0) };
      case "palm_cup":
        return { ...pose, palm_cup: clampVal(value, lim ? 0 : -1.5, lim ? 1 : 2.0) };
      case "wrist_tilt":
        return { ...pose, wrist_tilt: clampVal(value, lim ? -75 : -175, lim ? 75 : 175) };
      case "wrist_turn":
        return { ...pose, wrist_turn: clampVal(value, lim ? -30 : -175, lim ? 30 : 175) };
      case "wrist_roll":
        return { ...pose, wrist_roll: clampVal(value, lim ? -90 : -175, lim ? 90 : 175) };
      case "mirror_left":
        return { ...pose, mirror_left: value >= 0.5 };
      case "anatomical_limits":
        return { ...pose, anatomical_limits: value >= 0.5 };
      default:
        return pose;
    }
  }

  const nextFingers = [...pose.fingers] as HandPoseState["fingers"];
  const cur = { ...nextFingers[finger] };
  switch (param) {
    case "curl":
      cur.curl = clampVal(value, lim ? -1 : -2.5, lim ? 1.2 : 2.5);
      break;
    case "splay": {
      const m = finger === 0 ? 25 : 20;
      cur.splay = clampVal(value, lim ? -m : -175, lim ? m : 175);
      break;
    }
    case "twist": {
      cur.twist = clampVal(
        value,
        lim ? (finger === 0 ? -25 : -12) : -175,
        lim ? (finger === 0 ? 30 : 12) : 175
      );
      break;
    }
    case "mcp_deg":
      cur.mcp_deg = clampVal(
        value,
        lim ? (finger === 0 ? -15 : -40) : -175,
        lim ? (finger === 0 ? 38 : 95) : 175
      );
      break;
    case "pip_deg":
      cur.pip_deg = clampVal(
        value,
        lim ? (finger === 0 ? -15 : -20) : -175,
        lim ? (finger === 0 ? 55 : 110) : 175
      );
      break;
    case "dip_deg":
      cur.dip_deg = clampVal(
        value,
        lim ? (finger === 0 ? -15 : -20) : -175,
        lim ? (finger === 0 ? 70 : 85) : 175
      );
      break;
    case "pinned":
      cur.pinned = value >= 0.5;
      break;
    default:
      return pose;
  }
  nextFingers[finger] = cur;
  return { ...pose, fingers: nextFingers };
}

function pointToSegmentDist(
  px: number,
  py: number,
  ax: number,
  ay: number,
  bx: number,
  by: number
): number {
  const vx = bx - ax;
  const vy = by - ay;
  const lenSq = vx * vx + vy * vy;
  if (lenSq <= 1e-4) return Math.hypot(px - ax, py - ay);
  const t = Math.max(0, Math.min(1, ((px - ax) * vx + (py - ay) * vy) / lenSq));
  return Math.hypot(px - (ax + vx * t), py - (ay + vy * t));
}

export const App: React.FC = () => {
  const [state, setState] = useState<HeliodonState>(() => createDefaultState());
  const [settings, setSettings] = useState<AppSettings>(() => createDefaultSettings());
  const [activeTab, setActiveTab] = useState<InspectorTab>("lighting");
  const [selectedHandPart, setSelectedHandPart] = useState<HandPartSelection>(1);
  const [handRigSubTab, setHandRigSubTab] = useState<HandRigSubTab>("macros");
  const [fingerDragVisual, setFingerDragVisual] = useState<FingerDragVisual | null>(null);
  const [selectedLightId, setSelectedLightId] = useState<string>("key_1");
  const [presets, setPresets] = useState<PresetFile[]>([]);
  const [userModels, setUserModels] = useState<UserModelInfo[]>([]);
  const [importingMesh, setImportingMesh] = useState(false);
  const [lastMeshReport, setLastMeshReport] = useState<MeshOptimizationReport | null>(null);
  const [customHdriName, setCustomHdriName] = useState<string | null>(null);
  const [toastMessage, setToastMessage] = useState<string | null>(null);
  const [compactMode, setCompactMode] = useState(false);
  const [compactLightOpen, setCompactLightOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [pinnedOnTop, setPinnedOnTop] = useState(false);
  const [windowOpacity, setWindowOpacity] = useState(1.0);
  const [eyedropperActive, setEyedropperActive] = useState(false);
  const [pickedPixel, setPickedPixel] = useState<PickedPixel | null>(null);
  const [hoverInfo, setHoverInfo] = useState<GizmoHoverInfo | null>(null);
  const [abActive, setAbActive] = useState(false);
  const [abHasSnapshot, setAbHasSnapshot] = useState(false);
  const [refPhotoName, setRefPhotoName] = useState<string | null>(null);
  const [refLowConfidence, setRefLowConfidence] = useState(false);
  const [pinModeActive, setPinModeActive] = useState(false);
  const [pinHighlightUv, setPinHighlightUv] = useState<[number, number] | null>(null);
  const [pinShadowUv, setPinShadowUv] = useState<[number, number] | null>(null);
  const [undoCounts, setUndoCounts] = useState<{ undo: number; redo: number }>({
    undo: 0,
    redo: 0,
  });

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const refImageRef = useRef<DecodedRefImage | null>(null);
  const dirtyRef = useRef<boolean>(true);
  const stateRef = useRef<HeliodonState>(state);
  const settingsRef = useRef<AppSettings>(settings);
  const windowOpacityRef = useRef<number>(windowOpacity);
  const selectedLightIdRef = useRef<string>(selectedLightId);
  const activeTabRef = useRef<InspectorTab>(activeTab);
  const handRigSubTabRef = useRef<HandRigSubTab>(handRigSubTab);
  const compactModeRef = useRef<boolean>(compactMode);
  const pinnedOnTopRef = useRef<boolean>(pinnedOnTop);

  const inFlightRef = useRef<boolean>(false);
  const rafScheduledRef = useRef<boolean>(false);
  const fadeAnimatingRef = useRef<boolean>(false);
  const lastFadeTsRef = useRef<number>(0);
  const toastTimerRef = useRef<number | null>(null);
  const idleTrimTimerRef = useRef<number | null>(null);
  const idleTrimmedRef = useRef<boolean>(false);
  const lastFrameRef = useRef<{ rgba: Uint8ClampedArray; width: number; height: number } | null>(
    null
  );
  const interactiveScaleRef = useRef<number>(1.0);
  const settleTimerRef = useRef<number | null>(null);
  const sliderGestureActiveRef = useRef<boolean>(false);
  const sliderBaselineRef = useRef<HeliodonState | null>(null);
  const wheelUndoTimerRef = useRef<number | null>(null);
  const sessionSyncTimerRef = useRef<number | null>(null);
  const suppressNextSyncWriteRef = useRef<boolean>(false);
  const settingsSaveTimerRef = useRef<number | null>(null);
  const [customHandPoses, setCustomHandPoses] = useState<CustomHandPoseSummary[]>([]);
  const activeTransformDragRef = useRef<{
    axis: number;
    mode: TransformToolMode;
    slotIdx: number;
    startX: number;
    startY: number;
    startSlot: SceneSlotState;
    inFlight: boolean;
    pending: { x: number; y: number; w: number; h: number; shiftHeld: boolean } | null;
  } | null>(null);
  const abSnapshotRef = useRef<{
    lighting: HeliodonState["lighting"];
    material: HeliodonState["material"];
    value_study: HeliodonState["value_study"];
    camera: HeliodonState["camera"];
  } | null>(null);

  const undoStackRef = useRef<HeliodonState[]>([]);
  const redoStackRef = useRef<HeliodonState[]>([]);
  const gestureActiveRef = useRef<boolean>(false);
  const poseGestureBaselineRef = useRef<HeliodonState | null>(null);
  const projectedFingersRef = useRef<ProjectedFingerCapsule[]>([]);
  const activeFingerDragRef = useRef<{
    finger: HandFingerIndex;
    anchorX: number;
    anchorY: number;
  } | null>(null);
  const thumbIkDragRef = useRef<{
    active: boolean;
    anchorDepth: number | null;
    depthOffset: number;
    shiftAnchor: { x: number; y: number } | null;
    inFlight: boolean;
    pending: {
      cursorX: number;
      cursorY: number;
      viewW: number;
      viewH: number;
      shiftHeld: boolean;
      depthOffset: number;
    } | null;
  }>({
    active: false,
    anchorDepth: null,
    depthOffset: 0,
    shiftAnchor: null,
    inFlight: false,
    pending: null,
  });

  const fallbackGizmoRef = useRef<FallbackGizmoVisual>({
    cursorInside: true,
    hoveredLightIdx: -1,
    selectedLightIdx: 0,
    draggingLightIdx: -1,
    scrollGaugeActive: false,
  });
  const projectedPointsRef = useRef<ProjectedGizmoPoint[]>([]);
  const lastDragPtRef = useRef<{ x: number; y: number } | null>(null);
  const fallbackDragAltRef = useRef<boolean>(false);
  const fallbackDragBackRef = useRef<boolean>(false);

  const moveInFlightRef = useRef<boolean>(false);
  const pendingMoveRef = useRef<PendingMoveArgs | null>(null);
  const moveRafRef = useRef<number | null>(null);

  useEffect(() => {
    settingsRef.current = settings;
  }, [settings]);

  useEffect(() => {
    windowOpacityRef.current = windowOpacity;
  }, [windowOpacity]);

  useEffect(() => {
    selectedLightIdRef.current = selectedLightId;
  }, [selectedLightId]);

  useEffect(() => {
    activeTabRef.current = activeTab;
  }, [activeTab]);

  useEffect(() => {
    handRigSubTabRef.current = handRigSubTab;
  }, [handRigSubTab]);

  useEffect(() => {
    compactModeRef.current = compactMode;
    if (!compactMode) {
      setCompactLightOpen(false);
    }
  }, [compactMode]);

  useEffect(() => {
    pinnedOnTopRef.current = pinnedOnTop;
  }, [pinnedOnTop]);

  const showToast = useCallback((msg: string) => {
    setToastMessage(msg);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setToastMessage(null);
    }, 3200);
  }, []);

  const syncUndoCounts = useCallback(() => {
    setUndoCounts({
      undo: undoStackRef.current.length,
      redo: redoStackRef.current.length,
    });
  }, []);

  const refreshProjectedPoints = useCallback((st: HeliodonState) => {
    if (!isTauriRuntime()) return;
    const rect = canvasRef.current?.getBoundingClientRect();
    const w = Math.max(64, rect?.width || 640);
    const h = Math.max(64, rect?.height || 480);
    const includeHand = isHandAsset(st.asset.asset_id);
    void nativeViewportOverlays(st, w, h, includeHand)
      .then((payload) => {
        if (!payload) return;
        projectedPointsRef.current = payload.gizmoPoints;
        projectedFingersRef.current = includeHand ? payload.handFingers : [];
      })
      .catch(() => {});
  }, []);

  const cancelIdleTrim = useCallback(() => {
    if (idleTrimTimerRef.current !== null) {
      window.clearTimeout(idleTrimTimerRef.current);
      idleTrimTimerRef.current = null;
    }
    idleTrimmedRef.current = false;
  }, []);

  const scheduleIdleTrim = useCallback(() => {
    if (!isTauriRuntime()) return;
    if (idleTrimTimerRef.current !== null) {
      window.clearTimeout(idleTrimTimerRef.current);
    }
    idleTrimTimerRef.current = window.setTimeout(() => {
      idleTrimTimerRef.current = null;
      if (!dirtyRef.current && !inFlightRef.current && !fadeAnimatingRef.current && !idleTrimmedRef.current) {
        idleTrimmedRef.current = true;
        void trimIdleMemory().catch(() => {});
      }
    }, IDLE_TRIM_DELAY_MS);
  }, []);

  const setHoverInfoSafe = useCallback((next: GizmoHoverInfo | null) => {
    setHoverInfo((prev) => (hoverInfoEqual(prev, next) ? prev : next));
  }, []);

  const scheduleSaveSettings = useCallback((next: AppSettings) => {
    if (settingsSaveTimerRef.current !== null) {
      window.clearTimeout(settingsSaveTimerRef.current);
    }
    settingsSaveTimerRef.current = window.setTimeout(() => {
      settingsSaveTimerRef.current = null;
      void saveAppSettings(next);
    }, 200);
  }, []);

  // Event-driven dirty renderer (strictly ZERO 60Hz RAF loop when idle!)
  const scheduleRender = useCallback(() => {
    cancelIdleTrim();
    if (rafScheduledRef.current) {
      return;
    }
    rafScheduledRef.current = true;
    window.requestAnimationFrame((ts) => {
      rafScheduledRef.current = false;

      if (fadeAnimatingRef.current) {
        const dt = lastFadeTsRef.current ? Math.min(60, ts - lastFadeTsRef.current) : 16;
        lastFadeTsRef.current = ts;
        if (isTauriRuntime()) {
          void nativeGizmoTickFade(stateRef.current, dt)
            .then((stillAnimating) => {
              const wasAnimating = fadeAnimatingRef.current;
              fadeAnimatingRef.current = stillAnimating;
              if (stillAnimating || wasAnimating) {
                dirtyRef.current = true;
                scheduleRender();
              }
            })
            .catch(() => {
              fadeAnimatingRef.current = false;
            });
        } else {
          fadeAnimatingRef.current = false;
        }
      } else {
        lastFadeTsRef.current = 0;
      }

      const canvas = canvasRef.current;
      if (!canvas || !dirtyRef.current || inFlightRef.current) {
        return;
      }

      const rect = canvas.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) {
        return;
      }
      const { targetW: baseW, targetH: baseH, dpr: baseDpr } = computeRenderDimensions(
        rect.width,
        rect.height,
        settingsRef.current.renderResolutionCap,
        settingsRef.current.qualityPreset === "high_quality"
      );
      const scale = interactiveScaleRef.current;
      const targetW = scale < 0.99 ? Math.max(128, Math.round(baseW * scale)) : baseW;
      const targetH = scale < 0.99 ? Math.max(128, Math.round(baseH * scale)) : baseH;
      const dpr = baseDpr * (targetW / Math.max(1, baseW));

      const snapshot = stateRef.current;
      dirtyRef.current = false;

      if (isTauriRuntime()) {
        inFlightRef.current = true;
        void renderNativePreviewRgba8(snapshot, targetW, targetH, dpr)
          .then((frame) => {
            if (!frame) {
              return;
            }
            lastFrameRef.current = {
              rgba: frame.rgba,
              width: frame.width,
              height: frame.height,
            };
            const ctx = canvas.getContext("2d");
            if (ctx) {
              if (canvas.width !== frame.width || canvas.height !== frame.height) {
                canvas.width = frame.width;
                canvas.height = frame.height;
              }
              ctx.putImageData(new ImageData(frame.rgba, frame.width, frame.height), 0, 0);
            }
            refreshProjectedPoints(snapshot);
          })
          .catch(() => {
            lastFrameRef.current = null;
            if (canvas.width !== targetW || canvas.height !== targetH) {
              canvas.width = targetW;
              canvas.height = targetH;
            }
            const refSrc = refImageRef.current
              ? {
                  canvas: refImageRef.current.bitmapCanvas,
                  width: refImageRef.current.width,
                  height: refImageRef.current.height,
                }
              : null;
            drawAnalyticalFallback(canvas, snapshot, fallbackGizmoRef.current, refSrc);
          })
          .finally(() => {
            inFlightRef.current = false;
            if (dirtyRef.current || fadeAnimatingRef.current) {
              scheduleRender();
            } else {
              scheduleIdleTrim();
            }
          });
      } else {
        lastFrameRef.current = null;
        if (canvas.width !== targetW || canvas.height !== targetH) {
          canvas.width = targetW;
          canvas.height = targetH;
        }
        const refSrc = refImageRef.current
          ? {
              canvas: refImageRef.current.bitmapCanvas,
              width: refImageRef.current.width,
              height: refImageRef.current.height,
            }
          : null;
        drawAnalyticalFallback(canvas, snapshot, fallbackGizmoRef.current, refSrc);
      }
    });
  }, [cancelIdleTrim, refreshProjectedPoints, scheduleIdleTrim]);

  const enterInteractiveScale = useCallback(() => {
    if (settleTimerRef.current !== null) {
      window.clearTimeout(settleTimerRef.current);
      settleTimerRef.current = null;
    }
    interactiveScaleRef.current =
      settingsRef.current.qualityPreset === "high_performance" ? 0.65 : 1.0;
  }, []);

  const scheduleFullResSettle = useCallback(
    (delayMs = 120) => {
      if (settleTimerRef.current !== null) {
        window.clearTimeout(settleTimerRef.current);
      }
      settleTimerRef.current = window.setTimeout(() => {
        settleTimerRef.current = null;
        if (interactiveScaleRef.current < 0.99) {
          interactiveScaleRef.current = 1.0;
          dirtyRef.current = true;
          scheduleRender();
        }
      }, delayMs);
    },
    [scheduleRender]
  );

  const commitState = useCallback(
    (updater: (prev: HeliodonState) => HeliodonState, pushUndo = true) => {
      setState((prev) => {
        const nextRaw = updater(prev);
        if (nextRaw === prev) {
          return prev;
        }
        if (pushUndo && !gestureActiveRef.current) {
          undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), prev];
          redoStackRef.current = [];
          syncUndoCounts();
        }
        const updated = bumpState(prev, nextRaw);
        stateRef.current = updated;
        dirtyRef.current = true;
        scheduleRender();
        return updated;
      });
    },
    [scheduleRender, syncUndoCounts]
  );

  const handleUndo = useCallback(() => {
    const stack = undoStackRef.current;
    if (stack.length === 0) {
      return;
    }
    const prev = stack[stack.length - 1];
    undoStackRef.current = stack.slice(0, -1);
    redoStackRef.current = [...redoStackRef.current, stateRef.current];
    syncUndoCounts();
    stateRef.current = prev;
    setState(prev);
    dirtyRef.current = true;
    scheduleRender();
    showToast("Undo");
  }, [scheduleRender, showToast, syncUndoCounts]);

  const handleRedo = useCallback(() => {
    const stack = redoStackRef.current;
    if (stack.length === 0) {
      return;
    }
    const next = stack[stack.length - 1];
    redoStackRef.current = stack.slice(0, -1);
    undoStackRef.current = [...undoStackRef.current, stateRef.current];
    syncUndoCounts();
    stateRef.current = next;
    setState(next);
    dirtyRef.current = true;
    scheduleRender();
    showToast("Redo");
  }, [scheduleRender, showToast, syncUndoCounts]);

  const refreshUserModels = useCallback(() => {
    void listUserModels()
      .then((items) => setUserModels(items))
      .catch(() => setUserModels([]));
  }, []);

  // Load startup settings, presets, and custom user models
  useEffect(() => {
    void loadAppSettings().then((loaded) => {
      setSettings(loaded);
      settingsRef.current = loaded;
      setWindowOpacity(loaded.compactOpacity);
      if (isTauriRuntime()) {
        const shadowMapSize = loaded.qualityPreset === "high_performance" ? 1024 : 2048;
        void setRenderQuality(!loaded.lowMemoryMode, shadowMapSize)
          .then(() => {
            dirtyRef.current = true;
            scheduleRender();
          })
          .catch(() => {});
      }
      commitState(
        (s) => ({
          ...s,
          ui: {
            ...s.ui,
            theme: loaded.theme,
            mode: loaded.defaultMode,
            gizmos_auto_hide: !loaded.gizmosAlwaysVisible,
          },
          sync_meta: {
            ...s.sync_meta,
            live_sync_enabled: loaded.liveSyncEnabled,
          },
        }),
        false
      );
    });
    void listPresets()
      .then((items) => setPresets(items))
      .catch(() => setPresets([]));
    void listCustomHandPoses()
      .then((items) => setCustomHandPoses(items))
      .catch(() => setCustomHandPoses([]));
    refreshUserModels();
  }, [commitState, refreshUserModels, scheduleRender]);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", state.ui.theme);
    document.documentElement.setAttribute("data-mode", state.ui.mode);
  }, [state.ui.theme, state.ui.mode]);

  useEffect(() => {
    scheduleRender();
    const onResize = () => {
      dirtyRef.current = true;
      scheduleRender();
    };
    window.addEventListener("resize", onResize);
    let ro: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined" && canvasRef.current) {
      ro = new ResizeObserver(() => {
        dirtyRef.current = true;
        scheduleRender();
      });
      ro.observe(canvasRef.current);
    }
    const onVisibilityChange = () => {
      if (document.hidden && isTauriRuntime()) {
        cancelIdleTrim();
        if (!idleTrimmedRef.current) {
          idleTrimmedRef.current = true;
          void trimIdleMemory().catch(() => {});
        }
      }
    };
    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => {
      window.removeEventListener("resize", onResize);
      document.removeEventListener("visibilitychange", onVisibilityChange);
      ro?.disconnect();
      if (idleTrimTimerRef.current !== null) {
        window.clearTimeout(idleTrimTimerRef.current);
      }
    };
  }, [cancelIdleTrim, scheduleRender]);

  useEffect(() => {
    void setAtelierBridgeEnabled(state.sync_meta.live_sync_enabled).catch(() => {});
    if (!state.sync_meta.live_sync_enabled) {
      if (sessionSyncTimerRef.current !== null) {
        window.clearTimeout(sessionSyncTimerRef.current);
        sessionSyncTimerRef.current = null;
      }
      return;
    }
    if (suppressNextSyncWriteRef.current) {
      suppressNextSyncWriteRef.current = false;
      return;
    }
    if (gestureActiveRef.current || sliderGestureActiveRef.current) {
      return;
    }
    if (sessionSyncTimerRef.current !== null) {
      window.clearTimeout(sessionSyncTimerRef.current);
    }
    sessionSyncTimerRef.current = window.setTimeout(() => {
      sessionSyncTimerRef.current = null;
      void writeSessionSync(stateRef.current).catch(() => {});
    }, 120);
    return () => {
      if (sessionSyncTimerRef.current !== null) {
        window.clearTimeout(sessionSyncTimerRef.current);
        sessionSyncTimerRef.current = null;
      }
    };
  }, [state]);

  useEffect(() => {
    if (!state.sync_meta.live_sync_enabled) {
      return;
    }
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    if (isTauriRuntime()) {
      void listenAtelierBridgeSync((remote, sourceApp) => {
        if (cancelled) return;
        if (remote.sync_meta.revision <= stateRef.current.sync_meta.revision) {
          return;
        }
        suppressNextSyncWriteRef.current = true;
        stateRef.current = remote;
        setState(remote);
        dirtyRef.current = true;
        scheduleRender();
        showToast(sourceApp === "krita_docker" ? "Synced from Krita" : "Synced from peer");
      }).then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlisten = fn;
        }
      });
    } else {
      const onStorage = (ev: StorageEvent) => {
        if (ev.key !== "heliodon_session_sync_v1" || !ev.newValue) return;
        try {
          const parsed = normalizeLegacyState(JSON.parse(ev.newValue) as HeliodonState);
          if (
            parsed.sync_meta.source_app !== "desktop_pc" &&
            parsed.sync_meta.revision > stateRef.current.sync_meta.revision
          ) {
            suppressNextSyncWriteRef.current = true;
            stateRef.current = parsed;
            setState(parsed);
            dirtyRef.current = true;
            scheduleRender();
          }
        } catch {
          // ignore malformed storage sync payload
        }
      };
      window.addEventListener("storage", onStorage);
      unlisten = () => window.removeEventListener("storage", onStorage);
    }
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [state.sync_meta.live_sync_enabled, scheduleRender, showToast]);

  useEffect(() => {
    const idx = state.lighting.lights.findIndex((l) => l.id === selectedLightId);
    if (idx < 0) {
      const first = state.lighting.lights[0];
      if (first) {
        setSelectedLightId(first.id);
        fallbackGizmoRef.current.selectedLightIdx = 0;
      }
    } else {
      fallbackGizmoRef.current.selectedLightIdx = idx;
    }
  }, [state.lighting.lights, selectedLightId]);

  const buildFallbackCleanExportCanvas = useCallback((): HTMLCanvasElement | null => {
    const srcCanvas = canvasRef.current;
    if (!srcCanvas) return null;
    const clean = document.createElement("canvas");
    clean.width = Math.max(512, srcCanvas.width || 1024);
    clean.height = Math.max(512, srcCanvas.height || 1024);
    drawAnalyticalFallback(clean, stateRef.current, undefined, null, { suppressOverlays: true });
    return clean;
  }, []);

  const handleCopyPngClipboard = useCallback(() => {
    const exportCanvas = isTauriRuntime() ? canvasRef.current : buildFallbackCleanExportCanvas();
    void copyPngToClipboard(stateRef.current, exportCanvas, true)
      .then((bytes) => {
        showToast(`Copied transparent PNG (${Math.max(1, Math.round(bytes / 1024))} KB)`);
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "PNG clipboard copy failed");
      });
  }, [buildFallbackCleanExportCanvas, showToast]);

  const handleExportPng = useCallback(() => {
    const saveBlob = (blob: Blob) => {
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `heliodon_${stateRef.current.asset.asset_id}.png`;
      a.click();
      URL.revokeObjectURL(url);
    };
    if (isTauriRuntime()) {
      void exportPngBytes(stateRef.current, 1024, 1024, true)
        .then((bytes) => {
          if (!bytes) return;
          const exactBytes = new Uint8Array(bytes.byteLength);
          exactBytes.set(bytes);
          saveBlob(new Blob([exactBytes], { type: "image/png" }));
          showToast("Exported 1024×1024 Transparent PNG");
        })
        .catch((err: unknown) => {
          showToast(err instanceof Error ? err.message : "PNG export failed");
        });
      return;
    }
    const c = buildFallbackCleanExportCanvas();
    if (c) {
      c.toBlob((blob) => {
        if (blob) {
          saveBlob(blob);
          showToast("Exported Transparent PNG");
        }
      }, "image/png");
    }
  }, [buildFallbackCleanExportCanvas, showToast]);

  const buildFallbackContactSheetCanvas = useCallback((): HTMLCanvasElement => {
    const tileW = 360;
    const tileH = 360;
    const sheet = document.createElement("canvas");
    sheet.width = tileW * 3;
    sheet.height = tileH;
    const sctx = sheet.getContext("2d");
    const canonical: Array<{ yaw: number; pitch: number }> = [
      { yaw: 0, pitch: 4 },
      { yaw: 38, pitch: 6 },
      { yaw: 86, pitch: 4 },
    ];
    const st = stateRef.current;
    for (let i = 0; i < 3; i++) {
      const slot = st.camera.slots[i];
      const camYaw = slot ? slot.yaw_deg : canonical[i].yaw;
      const camPitch = slot ? slot.pitch_deg : canonical[i].pitch;
      const tileState: HeliodonState = {
        ...st,
        ui: { ...st.ui, gizmos_visible: false },
        camera: {
          ...st.camera,
          yaw_deg: camYaw,
          pitch_deg: camPitch,
          distance: slot ? slot.distance : st.camera.distance,
          target: slot ? slot.target : st.camera.target,
          projection: slot ? slot.projection : st.camera.projection,
          focal_length_mm: slot ? slot.focal_length_mm : st.camera.focal_length_mm,
        },
      };
      const tile = document.createElement("canvas");
      tile.width = tileW;
      tile.height = tileH;
      drawAnalyticalFallback(tile, tileState, undefined, null, { suppressOverlays: true });
      sctx?.drawImage(tile, i * tileW, 0);
    }
    return sheet;
  }, []);

  const handleCopyContactSheet = useCallback(() => {
    const sheetCanvas = isTauriRuntime() ? canvasRef.current : buildFallbackContactSheetCanvas();
    void copyContactSheetToClipboard(stateRef.current, sheetCanvas, 512, 512, true)
      .then((bytes) => {
        showToast(`Copied 3-Slot Contact Sheet (${Math.max(1, Math.round(bytes / 1024))} KB)`);
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "Contact Sheet clipboard copy failed");
      });
  }, [buildFallbackContactSheetCanvas, showToast]);

  const handleExportContactSheet = useCallback(() => {
    const saveBlob = (blob: Blob) => {
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `heliodon_sheet_${stateRef.current.asset.asset_id}.png`;
      a.click();
      URL.revokeObjectURL(url);
    };
    if (isTauriRuntime()) {
      void exportContactSheetPngBytes(stateRef.current, 512, 512, true)
        .then((bytes) => {
          if (!bytes) return;
          const exactBytes = new Uint8Array(bytes.byteLength);
          exactBytes.set(bytes);
          saveBlob(new Blob([exactBytes], { type: "image/png" }));
          showToast("Exported 3-Slot Contact Sheet PNG (with Scene Card)");
        })
        .catch((err: unknown) => {
          showToast(err instanceof Error ? err.message : "Contact Sheet export failed");
        });
      return;
    }
    const sheet = buildFallbackContactSheetCanvas();
    sheet.toBlob((blob) => {
      if (blob) {
        saveBlob(blob);
        showToast("Exported 3-Slot Contact Sheet PNG");
      }
    }, "image/png");
  }, [buildFallbackContactSheetCanvas, showToast]);

  const handleCameraSlot = useCallback(
    (slotIdx: number, save: boolean) => {
      if (save) {
        commitState((s) => {
          const nextSlots = [...s.camera.slots] as HeliodonState["camera"]["slots"];
          nextSlots[slotIdx] = {
            yaw_deg: s.camera.yaw_deg,
            pitch_deg: s.camera.pitch_deg,
            distance: s.camera.distance,
            target: [...s.camera.target] as [number, number, number],
            projection: s.camera.projection,
            focal_length_mm: s.camera.focal_length_mm,
          };
          return { ...s, camera: { ...s.camera, slots: nextSlots } };
        });
        showToast(`Saved Camera Slot ${slotIdx + 1}`);
        return;
      }
      const existing = stateRef.current.camera.slots[slotIdx];
      if (!existing) {
        showToast(`Camera Slot ${slotIdx + 1} empty (Shift+${slotIdx + 1} to save)`);
        return;
      }
      commitState((s) => ({
        ...s,
        camera: {
          ...s.camera,
          yaw_deg: existing.yaw_deg,
          pitch_deg: existing.pitch_deg,
          distance: existing.distance,
          target: [...existing.target] as [number, number, number],
          projection: existing.projection,
          focal_length_mm: existing.focal_length_mm,
        },
      }));
      showToast(`Recalled Camera Slot ${slotIdx + 1}`);
    },
    [commitState, showToast]
  );

  const handleResetCamera = useCallback(() => {
    const defCam = createDefaultState().camera;
    commitState((s) => ({
      ...s,
      camera: {
        ...defCam,
        slots: s.camera.slots,
      },
    }));
    showToast("Reset camera view");
  }, [commitState, showToast]);

  const handleResetAllScene = useCallback(() => {
    const fresh = createDefaultState();
    setSelectedLightId("key_1");
    refImageRef.current = null;
    setRefPhotoName(null);
    setRefLowConfidence(false);
    setPinModeActive(false);
    setPinHighlightUv(null);
    setPinShadowUv(null);
    void clearRefPhoto().catch(() => {});
    commitState((s) => ({
      ...fresh,
      ui: {
        ...fresh.ui,
        theme: s.ui.theme,
        mode: s.ui.mode,
        gizmos_auto_hide: !settingsRef.current.gizmosAlwaysVisible,
      },
      sync_meta: {
        ...fresh.sync_meta,
        live_sync_enabled: settingsRef.current.liveSyncEnabled,
      },
    }));
    showToast("Restored entire scene to defaults");
  }, [commitState, showToast]);

  const handleTogglePin = useCallback(() => {
    const next = !pinnedOnTopRef.current;
    setPinnedOnTop(next);
    const preservedOpacity = windowOpacityRef.current;
    void setWindowAlwaysOnTop(next)
      .then(() => {
        if (preservedOpacity < 0.999) {
          return setNativeWindowOpacity(preservedOpacity);
        }
        return undefined;
      })
      .catch(() => {});
    showToast(next ? "Pinned Always on Top" : "Unpinned Window");
  }, [showToast]);

  const handleToggleCompact = useCallback(() => {
    const next = !compactModeRef.current;
    setCompactMode(next);
    const targetOpacity =
      windowOpacityRef.current < 0.999
        ? windowOpacityRef.current
        : settingsRef.current.compactOpacity;
    if (next && targetOpacity < 0.999) {
      setWindowOpacity(targetOpacity);
    }
    void setWindowCompactMode(next)
      .then(() => {
        if (next || windowOpacityRef.current < 0.999) {
          return setNativeWindowOpacity(targetOpacity);
        }
        return undefined;
      })
      .catch(() => {});
  }, []);

  const handleToggleLightSolo = useCallback(
    (lightIdx: number) => {
      commitState((s) => {
        const target = s.lighting.lights[lightIdx];
        if (!target) return s;
        const nextSolo = !target.solo;
        return {
          ...s,
          lighting: {
            ...s.lighting,
            lights: s.lighting.lights.map((l, i) => ({ ...l, solo: nextSolo && i === lightIdx })),
          },
        };
      });
    },
    [commitState]
  );

  const handleToggleLightMute = useCallback(
    (lightIdx: number) => {
      commitState((s) => ({
        ...s,
        lighting: {
          ...s.lighting,
          lights: s.lighting.lights.map((l, i) =>
            i === lightIdx ? { ...l, muted: !l.muted } : l
          ),
        },
      }));
    },
    [commitState]
  );

  const handleSetLightKind = useCallback(
    (lightIdx: number, kind: LightKind) => {
      commitState((s) => ({
        ...s,
        lighting: {
          ...s.lighting,
          lights: s.lighting.lights.map((l, i) => (i === lightIdx ? { ...l, kind } : l)),
        },
      }));
    },
    [commitState]
  );

  const handleClearSoloMute = useCallback(() => {
    commitState((s) => ({
      ...s,
      lighting: {
        ...s.lighting,
        lights: s.lighting.lights.map((l) => ({ ...l, solo: false, muted: false })),
      },
    }));
  }, [commitState]);

  const handleApplyCameraAngle = useCallback(
    (angle: CameraAnglePreset) => {
      if (stateRef.current.camera.locked) {
        showToast("Camera is locked (press L to unlock)");
        return;
      }
      const spec = QUICK_CAMERA_ANGLES[angle];
      commitState((s) => ({
        ...s,
        camera: {
          ...s.camera,
          yaw_deg: spec.yaw_deg,
          pitch_deg: spec.pitch_deg,
        },
      }));
      showToast(`Camera: ${spec.label}`);
    },
    [commitState, showToast]
  );

  const handleToggleAbCompare = useCallback(
    (storeOnly: boolean) => {
      const st = stateRef.current;
      const captureSnap = (cur: HeliodonState) => ({
        lighting: structuredClone(cur.lighting),
        material: structuredClone(cur.material),
        value_study: structuredClone(cur.value_study),
        camera: structuredClone(cur.camera),
      });
      if (storeOnly || !abSnapshotRef.current) {
        abSnapshotRef.current = captureSnap(st);
        setAbHasSnapshot(true);
        setAbActive(false);
        showToast(storeOnly ? "Saved Snapshot A" : "Saved Snapshot A (press \\ to compare)");
        return;
      }
      const saved = abSnapshotRef.current;
      abSnapshotRef.current = captureSnap(st);
      setAbHasSnapshot(true);
      setAbActive((prev) => {
        const next = !prev;
        showToast(next ? "Showing Snapshot A" : "Showing Live B");
        return next;
      });
      commitState((s) => ({
        ...s,
        lighting: saved.lighting,
        material: saved.material,
        value_study: saved.value_study,
        camera: saved.camera,
      }));
    },
    [commitState, showToast]
  );

  const handleSliderDragStart = useCallback(() => {
    if (sliderBaselineRef.current === null) {
      sliderBaselineRef.current = stateRef.current;
    }
    sliderGestureActiveRef.current = true;
    gestureActiveRef.current = true;
    enterInteractiveScale();
  }, [enterInteractiveScale]);

  const handleSliderDragEnd = useCallback(() => {
    sliderGestureActiveRef.current = false;
    gestureActiveRef.current = false;
    const baseline = sliderBaselineRef.current;
    sliderBaselineRef.current = null;
    if (baseline && stateRef.current !== baseline) {
      undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), baseline];
      redoStackRef.current = [];
      syncUndoCounts();
    }
    if (stateRef.current.sync_meta.live_sync_enabled) {
      void writeSessionSync(stateRef.current).catch(() => {});
    }
    scheduleFullResSettle(120);
  }, [scheduleFullResSettle, syncUndoCounts]);

  // Global Remappable Hotkeys + Windows Alt-Menu Focus-Steal Prevention
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Alt") {
        e.preventDefault();
        return;
      }
      if (settingsOpen) {
        return;
      }
      const tag = (e.target as HTMLElement | null)?.tagName ?? "";
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
        return;
      }
      if (e.key === "Escape") {
        setPinModeActive(false);
        if (stateRef.current.transform_mode !== "none") {
          e.preventDefault();
          commitState((s) => ({ ...s, transform_mode: "none" }), false);
        }
      }
      const sc = settingsRef.current.shortcuts;
      if (stateRef.current.ui.mode === "advanced" && matchesShortcut(e, sc.transformMove)) {
        e.preventDefault();
        commitState(
          (s) => ({
            ...s,
            transform_mode: s.transform_mode === "move" ? "none" : "move",
          }),
          false
        );
        return;
      } else if (stateRef.current.ui.mode === "advanced" && matchesShortcut(e, sc.transformRotate)) {
        e.preventDefault();
        commitState(
          (s) => ({
            ...s,
            transform_mode: s.transform_mode === "rotate" ? "none" : "rotate",
          }),
          false
        );
        return;
      } else if (stateRef.current.ui.mode === "advanced" && matchesShortcut(e, sc.transformScale)) {
        e.preventDefault();
        commitState(
          (s) => ({
            ...s,
            transform_mode: s.transform_mode === "scale" ? "none" : "scale",
          }),
          false
        );
        return;
      }
      if (matchesShortcut(e, sc.openSettings)) {
        e.preventDefault();
        setSettingsOpen(true);
      } else if (
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey &&
        !e.shiftKey &&
        isHandAsset(stateRef.current.asset.asset_id) &&
        stateRef.current.ui.mode === "advanced" &&
        activeTabRef.current === "rig" &&
        handRigSubTabRef.current === "fingers" &&
        (e.key === "0" || (e.key >= "1" && e.key <= "5"))
      ) {
        e.preventDefault();
        if (e.key === "0") {
          setSelectedHandPart("wrist");
        } else {
          setSelectedHandPart((Number(e.key) - 1) as HandFingerIndex);
        }
        setHandRigSubTab("fingers");
      } else if (matchesShortcut(e, sc.copyPng)) {
        e.preventDefault();
        handleCopyPngClipboard();
      } else if (matchesShortcut(e, sc.undo)) {
        e.preventDefault();
        handleUndo();
      } else if (
        matchesShortcut(e, sc.redo) ||
        ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "z")
      ) {
        e.preventDefault();
        handleRedo();
      } else if (matchesShortcut(e, sc.toggleCompact)) {
        e.preventDefault();
        handleToggleCompact();
      } else if (matchesShortcut(e, sc.togglePin)) {
        e.preventDefault();
        handleTogglePin();
      } else if (matchesShortcut(e, sc.toggleCompactLight)) {
        if (compactModeRef.current) {
          e.preventDefault();
          setCompactLightOpen((v) => !v);
        }
      } else if (matchesShortcut(e, sc.resetCamera)) {
        e.preventDefault();
        handleResetCamera();
      } else if (matchesShortcut(e, sc.toggleGizmos)) {
        e.preventDefault();
        if (stateRef.current.material.preset === "matcap") {
          return;
        }
        commitState((s) => ({
          ...s,
          ui: { ...s.ui, gizmos_visible: !s.ui.gizmos_visible },
        }));
      } else if (matchesShortcut(e, sc.flipH)) {
        e.preventDefault();
        commitState((s) => ({
          ...s,
          camera: { ...s.camera, flip_h: !s.camera.flip_h },
        }));
      } else if (matchesShortcut(e, sc.toggleEyedropper)) {
        e.preventDefault();
        setEyedropperActive((v) => !v);
      } else if (matchesShortcut(e, sc.soloLight)) {
        e.preventDefault();
        const idx = stateRef.current.lighting.lights.findIndex(
          (l) => l.id === selectedLightIdRef.current
        );
        if (idx >= 0) handleToggleLightSolo(idx);
      } else if (matchesShortcut(e, sc.valueCycle, true)) {
        e.preventDefault();
        if (e.shiftKey) {
          commitState((s) => ({
            ...s,
            value_study: {
              ...s.value_study,
              value_mode: s.value_study.value_mode === "notan_3t" ? "off" : "notan_3t",
            },
          }));
        } else {
          const cycle: ValueMode[] = ["off", "oklab", "notan_2t", "notan_3t", "notan_5t"];
          commitState((s) => {
            const cur = s.value_study.value_mode;
            const next = cycle[(cycle.indexOf(cur) + 1) % cycle.length];
            return { ...s, value_study: { ...s.value_study, value_mode: next } };
          });
        }
      } else if (matchesShortcut(e, sc.toggleSquint)) {
        e.preventDefault();
        commitState((s) => ({
          ...s,
          value_study: { ...s.value_study, squint_enabled: !s.value_study.squint_enabled },
        }));
      } else if (matchesShortcut(e, sc.toggleTerminator)) {
        e.preventDefault();
        if (stateRef.current.material.preset === "matcap") {
          return;
        }
        commitState((s) => ({
          ...s,
          value_study: {
            ...s.value_study,
            terminator_enabled: !s.value_study.terminator_enabled,
          },
        }));
      } else if (matchesShortcut(e, sc.togglePlanar)) {
        e.preventDefault();
        commitState((s) => ({
          ...s,
          material: { ...s.material, planar_shading: !s.material.planar_shading },
        }));
      } else if (matchesShortcut(e, sc.toggleCameraLock)) {
        e.preventDefault();
        commitState((s) => ({
          ...s,
          camera: { ...s.camera, locked: !s.camera.locked },
        }));
      } else if (matchesShortcut(e, sc.toggleOrtho)) {
        e.preventDefault();
        commitState((s) => ({
          ...s,
          camera: {
            ...s.camera,
            projection: s.camera.projection === "ortho" ? "perspective" : "ortho",
          },
        }));
      } else if (matchesShortcut(e, sc.abCompare, true)) {
        e.preventDefault();
        handleToggleAbCompare(e.shiftKey);
      } else if (matchesShortcut(e, sc.slot1, true)) {
        e.preventDefault();
        handleCameraSlot(0, e.shiftKey);
      } else if (matchesShortcut(e, sc.slot2, true)) {
        e.preventDefault();
        handleCameraSlot(1, e.shiftKey);
      } else if (matchesShortcut(e, sc.slot3, true)) {
        e.preventDefault();
        handleCameraSlot(2, e.shiftKey);
      }
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.key === "Alt") {
        e.preventDefault();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
    };
  }, [
    settingsOpen,
    commitState,
    handleCameraSlot,
    handleCopyPngClipboard,
    handleRedo,
    handleResetCamera,
    handleToggleAbCompare,
    handleToggleCompact,
    handleToggleLightSolo,
    handleTogglePin,
    handleUndo,
  ]);

  const applyNativeGizmoJson = useCallback(
    (jsonStr: string | null) => {
      if (!jsonStr) return;
      try {
        const parsed = normalizeLegacyState(JSON.parse(jsonStr) as HeliodonState);
        stateRef.current = parsed;
        setState(parsed);
        const selIdx = fallbackGizmoRef.current.selectedLightIdx;
        if (parsed.lighting.lights[selIdx]) {
          setSelectedLightId(parsed.lighting.lights[selIdx].id);
        }
        dirtyRef.current = true;
        scheduleRender();
      } catch {
        // ignore invalid json patch
      }
    },
    [scheduleRender]
  );

  // Unified hit-test: uses true 3D screen-projected coords when available in Tauri, else camera-adaptive fallback
  const hitTestGizmo = useCallback(
    (xLogical: number, yLogical: number, viewW: number, viewH: number): number => {
      const st = stateRef.current;
      if (!st.ui.gizmos_visible || st.material.preset === "matcap") return -1;

      if (isTauriRuntime() && projectedPointsRef.current.length === st.lighting.lights.length) {
        let bestIdx = -1;
        let bestScore = Infinity;
        for (const pt of projectedPointsRef.current) {
          const d = Math.hypot(xLogical - pt.x, yLogical - pt.y);
          const occluded = pt.depth < 0;
          if (d <= 24 && d + (occluded ? 4 : 0) < bestScore) {
            bestScore = d + (occluded ? 4 : 0);
            bestIdx = pt.idx;
          }
        }
        return bestIdx;
      }

      const vp3d = computeViewport3dRect(
        viewW,
        viewH,
        st.reference.view_mode,
        st.reference.split_pos,
        Boolean(refImageRef.current)
      );
      const cx = vp3d.x + vp3d.w * 0.5;
      const cy = vp3d.y + vp3d.h * 0.5;
      const orbitR =
        Math.min(vp3d.w, vp3d.h) *
        0.32 *
        effectiveOrbitRadius(st.camera.distance, st.camera.focal_length_mm);
      let bestIdx = -1;
      let bestScore = Infinity;
      for (let i = 0; i < st.lighting.lights.length; i++) {
        const p = projectLightToGizmo(
          st.lighting.lights[i],
          st.camera.yaw_deg,
          st.camera.pitch_deg,
          cx,
          cy,
          orbitR,
          st.camera.flip_h
        );
        const d = Math.hypot(xLogical - p.xPx, yLogical - p.yPx);
        if (d <= 24 && d + p.depth * 2 < bestScore) {
          bestScore = d + p.depth * 2;
          bestIdx = i;
        }
      }
      return bestIdx;
    },
    []
  );

  const updateFallbackHoverInfo = useCallback((viewW: number, viewH: number) => {
    const st = stateRef.current;
    const fg = fallbackGizmoRef.current;
    const idx = fg.draggingLightIdx >= 0 ? fg.draggingLightIdx : fg.hoveredLightIdx;
    if (idx < 0 || !st.lighting.lights[idx]) {
      setHoverInfoSafe(null);
      return;
    }
    const l = st.lighting.lights[idx];
    const vp3d = computeViewport3dRect(
      viewW,
      viewH,
      st.reference.view_mode,
      st.reference.split_pos,
      Boolean(refImageRef.current)
    );
    const orbitR =
      Math.min(vp3d.w, vp3d.h) *
      0.32 *
      effectiveOrbitRadius(st.camera.distance, st.camera.focal_length_mm);
    const p = projectLightToGizmo(
      l,
      st.camera.yaw_deg,
      st.camera.pitch_deg,
      vp3d.x + vp3d.w * 0.5,
      vp3d.y + vp3d.h * 0.5,
      orbitR,
      st.camera.flip_h
    );
    setHoverInfoSafe({
      hoveredLightIdx: fg.hoveredLightIdx,
      selectedLightIdx: fg.selectedLightIdx,
      draggingLightIdx: fg.draggingLightIdx,
      kind: KIND_CODES[l.kind],
      kelvin: l.kelvin,
      intensityPct: Math.round(l.intensity * 50),
      screenX: p.xPx,
      screenY: p.yPx,
      occluded: p.occluded,
      visible: st.ui.gizmos_visible,
    });
  }, [setHoverInfoSafe]);

  const handleViewportEnter = useCallback(() => {
    fallbackGizmoRef.current.cursorInside = true;
    if (isTauriRuntime()) {
      const rect = canvasRef.current?.getBoundingClientRect();
      void nativeGizmoPointerEnter(
        stateRef.current,
        rect?.width || 640,
        rect?.height || 480
      )
        .then((res) => {
          if (res?.animating) fadeAnimatingRef.current = true;
          dirtyRef.current = true;
          scheduleRender();
        })
        .catch(() => {});
    } else {
      dirtyRef.current = true;
      scheduleRender();
    }
  }, [scheduleRender]);

  const handleViewportLeave = useCallback(() => {
    fallbackGizmoRef.current.cursorInside = false;
    fallbackGizmoRef.current.hoveredLightIdx = -1;
    setHoverInfoSafe(null);
    if (isTauriRuntime()) {
      const rect = canvasRef.current?.getBoundingClientRect();
      void nativeGizmoPointerLeave(
        stateRef.current,
        rect?.width || 640,
        rect?.height || 480
      )
        .then((res) => {
          if (res?.changed) dirtyRef.current = true;
          if (res?.animating) fadeAnimatingRef.current = true;
          scheduleRender();
        })
        .catch(() => {});
    } else {
      dirtyRef.current = true;
      scheduleRender();
    }
  }, [scheduleRender, setHoverInfoSafe]);

  const handleViewportPointerDown = useCallback(
    (
      xLogical: number,
      yLogical: number,
      viewW: number,
      viewH: number,
      button: number,
      shiftHeld: boolean,
      altHeld: boolean,
      ctrlHeld: boolean,
      spaceHeld: boolean
    ): ViewportPointerDownResult => {
      const st = stateRef.current;
      lastDragPtRef.current = { x: xLogical, y: yLogical };
      const hitIdx = hitTestGizmo(xLogical, yLogical, viewW, viewH);
      const selectedIdx = Math.max(
        0,
        Math.min(st.lighting.lights.length - 1, fallbackGizmoRef.current.selectedLightIdx)
      );

      if (button === 2) {
        if (hitIdx >= 0) {
          fallbackGizmoRef.current.selectedLightIdx = hitIdx;
          if (st.lighting.lights[hitIdx]) {
            setSelectedLightId(st.lighting.lights[hitIdx].id);
          }
          if (isTauriRuntime()) {
            void nativeGizmoPointerDown(
              st,
              xLogical,
              yLogical,
              viewW,
              viewH,
              2,
              shiftHeld,
              altHeld,
              ctrlHeld,
              hitIdx
            )
              .then((res) => {
                if (res) {
                  fallbackGizmoRef.current.selectedLightIdx = res.hoverInfo.selectedLightIdx;
                  setHoverInfoSafe(res.hoverInfo);
                }
              })
              .catch(() => {});
          } else {
            updateFallbackHoverInfo(viewW, viewH);
          }
          return { mode: "gizmo", lightIdx: hitIdx };
        }
        return { mode: "locked" };
      }

      if (button === 1 || (button === 0 && (spaceHeld || (shiftHeld && hitIdx < 0 && !altHeld && !ctrlHeld)))) {
        if (st.camera.locked) {
          showToast("Camera is locked (press L to unlock)");
          return { mode: "locked" };
        }
        undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), st];
        redoStackRef.current = [];
        syncUndoCounts();
        gestureActiveRef.current = true;
        enterInteractiveScale();
        return { mode: "pan" };
      }

      if (button === 0 && ctrlHeld && !altHeld && hitIdx < 0) {
        if (st.camera.locked) {
          showToast("Camera is locked (press L to unlock)");
          return { mode: "locked" };
        }
        undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), st];
        redoStackRef.current = [];
        syncUndoCounts();
        gestureActiveRef.current = true;
        enterInteractiveScale();
        return { mode: "zoom" };
      }

      const isMatcap = st.material.preset === "matcap";
      if (!isMatcap && button === 0 && ((ctrlHeld && altHeld) || altHeld || hitIdx >= 0)) {
        undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), st];
        redoStackRef.current = [];
        syncUndoCounts();
        gestureActiveRef.current = true;
        enterInteractiveScale();

        if (isTauriRuntime()) {
          void nativeGizmoPointerDown(
            st,
            xLogical,
            yLogical,
            viewW,
            viewH,
            button,
            shiftHeld,
            altHeld,
            ctrlHeld,
            selectedIdx
          )
            .then((res) => {
              if (!res) return;
              fallbackGizmoRef.current.draggingLightIdx = res.hitLight;
              fallbackGizmoRef.current.selectedLightIdx = res.hoverInfo.selectedLightIdx;
              setHoverInfoSafe(res.hoverInfo);
              if (res.stateJson) applyNativeGizmoJson(res.stateJson);
              if (res.animating) fadeAnimatingRef.current = true;
              if (res.changed) {
                dirtyRef.current = true;
                scheduleRender();
              }
            })
            .catch(() => {});
          return { mode: "gizmo", lightIdx: hitIdx >= 0 ? hitIdx : selectedIdx };
        }

        const idx =
          ctrlHeld && altHeld ? selectedIdx : altHeld ? selectedIdx : Math.min(hitIdx, st.lighting.lights.length - 1);
        if (idx >= 0) {
          fallbackGizmoRef.current.selectedLightIdx = idx;
          fallbackGizmoRef.current.draggingLightIdx = idx;
          fallbackDragAltRef.current = altHeld && !ctrlHeld;
          const vp3d = computeViewport3dRect(
            viewW,
            viewH,
            st.reference.view_mode,
            st.reference.split_pos,
            Boolean(refImageRef.current)
          );
          const vpCx = vp3d.x + vp3d.w * 0.5;
          const vpCy = vp3d.y + vp3d.h * 0.5;
          const vpMinDim = Math.min(vp3d.w, vp3d.h);
          const orbitR =
            vpMinDim *
            0.32 *
            effectiveOrbitRadius(st.camera.distance, st.camera.focal_length_mm);
          const proj = projectLightToGizmo(
            st.lighting.lights[idx],
            st.camera.yaw_deg,
            st.camera.pitch_deg,
            vpCx,
            vpCy,
            orbitR,
            st.camera.flip_h
          );
          fallbackDragBackRef.current = proj.depth < 0;
          setSelectedLightId(st.lighting.lights[idx].id);
          if (ctrlHeld && altHeld) {
            const nx =
              ((xLogical - vpCx) / Math.max(24, vpMinDim * 0.24)) *
              (st.camera.flip_h ? -1 : 1);
            const ny = -(yLogical - vpCy) / Math.max(24, vpMinDim * 0.24);
            const rr = nx * nx + ny * ny;
            if (rr <= 1.2) {
              const nz = Math.sqrt(Math.max(0.05, 1 - Math.min(0.95, rr)));
              const sph = dirToSpherical({ x: nx, y: ny, z: nz });
              commitState(
                (s) =>
                  updateLightById(s, s.lighting.lights[idx].id, {
                    azimuth_deg: sph.azimuthDeg,
                    elevation_deg: sph.elevationDeg,
                  }),
                false
              );
            }
          }
          updateFallbackHoverInfo(viewW, viewH);
          dirtyRef.current = true;
          scheduleRender();
          return { mode: "gizmo", lightIdx: idx };
        }
      }

      if (
        button === 0 &&
        st.ui.mode === "advanced" &&
        st.transform_mode !== "none" &&
        !altHeld &&
        !ctrlHeld
      ) {
        const hitAxisFallback = hitTestFallbackTransformAxis(
          st,
          xLogical,
          yLogical,
          viewW,
          viewH,
          Boolean(refImageRef.current)
        );
        if (isTauriRuntime() || hitAxisFallback >= 0) {
          const slots = resolveSceneSlots(st);
          const activeSlotIdx = Math.max(0, Math.min(3, st.active_slot ?? 0));
          const activeSlot = slots[activeSlotIdx];
          if (activeSlot && activeSlot.enabled) {
            if (isTauriRuntime()) {
              undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), st];
              redoStackRef.current = [];
              syncUndoCounts();
              gestureActiveRef.current = true;
              enterInteractiveScale();
              activeTransformDragRef.current = {
                axis: Math.max(0, hitAxisFallback),
                mode: st.transform_mode,
                slotIdx: activeSlotIdx,
                startX: xLogical,
                startY: yLogical,
                startSlot: {
                  ...activeSlot,
                  position: [...activeSlot.position],
                  rotation_deg: [...activeSlot.rotation_deg],
                },
                inFlight: true,
                pending: null,
              };
              void transformDragBeginNative(st, xLogical, yLogical, viewW, viewH)
                .then((res) => {
                  const drag = activeTransformDragRef.current;
                  if (!drag) return;
                  drag.inFlight = false;
                  if (!res || res.axis < 0) {
                    activeTransformDragRef.current = null;
                    gestureActiveRef.current = false;
                    return;
                  }
                  drag.axis = res.axis;
                  if (res.stateJson) {
                    const parsed = normalizeLegacyState(
                      JSON.parse(res.stateJson) as HeliodonState
                    );
                    stateRef.current = parsed;
                    setState(parsed);
                    dirtyRef.current = true;
                    scheduleRender();
                  }
                })
                .catch(() => {
                  if (activeTransformDragRef.current) {
                    activeTransformDragRef.current.inFlight = false;
                  }
                });
              return { mode: "transform" };
            }
            if (hitAxisFallback >= 0) {
              undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), st];
              redoStackRef.current = [];
              syncUndoCounts();
              gestureActiveRef.current = true;
              enterInteractiveScale();
              activeTransformDragRef.current = {
                axis: hitAxisFallback,
                mode: st.transform_mode,
                slotIdx: activeSlotIdx,
                startX: xLogical,
                startY: yLogical,
                startSlot: {
                  ...activeSlot,
                  position: [...activeSlot.position],
                  rotation_deg: [...activeSlot.rotation_deg],
                },
                inFlight: false,
                pending: null,
              };
              return { mode: "transform" };
            }
          }
        }
      }

      if (button === 0 && isHandAsset(st.asset.asset_id) && !altHeld && !(ctrlHeld && altHeld)) {
        let bestFinger: HandFingerIndex | null = null;
        let bestScore = Infinity;
        for (const cap of projectedFingersRef.current) {
          for (let i = 0; i + 1 < cap.points.length; i++) {
            const [ax, ay] = cap.points[i];
            const [bx, by] = cap.points[i + 1];
            const d = pointToSegmentDist(xLogical, yLogical, ax, ay, bx, by);
            if (d <= 16 && d + cap.depth * 0.5 < bestScore) {
              bestScore = d + cap.depth * 0.5;
              bestFinger = cap.finger;
            }
          }
        }
        if (bestFinger !== null) {
          setSelectedHandPart(bestFinger);
          setHandRigSubTab("fingers");
          poseGestureBaselineRef.current = st;
          gestureActiveRef.current = true;
          enterInteractiveScale();
          activeFingerDragRef.current = {
            finger: bestFinger,
            anchorX: xLogical,
            anchorY: yLogical,
          };
          const fOv = st.asset.hand_pose.fingers[bestFinger];
          if (bestFinger === 0 && isTauriRuntime()) {
            thumbIkDragRef.current = {
              active: true,
              anchorDepth: null,
              depthOffset: 0,
              shiftAnchor: shiftHeld ? { x: xLogical, y: yLogical } : null,
              inFlight: false,
              pending: null,
            };
            setFingerDragVisual({
              finger: 0,
              anchorX: xLogical,
              anchorY: yLogical,
              targetX: xLogical,
              targetY: yLogical,
              mode: "ik",
              readout: shiftHeld ? "IK · Depth" : "IK · Thumb",
              progress01: 0,
            });
          } else if (shiftHeld) {
            if (bestFinger === 0) {
              const oppPct = Math.round(st.asset.hand_pose.thumb_opposition * 100);
              setFingerDragVisual({
                finger: bestFinger,
                anchorX: xLogical,
                anchorY: yLogical,
                mode: "opposition",
                readout: `Opp ${oppPct}%`,
                progress01: Math.max(0, Math.min(1, st.asset.hand_pose.thumb_opposition)),
              });
            } else {
              setFingerDragVisual({
                finger: bestFinger,
                anchorX: xLogical,
                anchorY: yLogical,
                mode: "splay",
                readout: `Splay ${Math.round(fOv.splay)}°`,
                progress01: Math.max(0, Math.min(1, (fOv.splay + 20) / 40)),
              });
            }
          } else {
            const curlPct = Math.round(fOv.curl * 100);
            setFingerDragVisual({
              finger: bestFinger,
              anchorX: xLogical,
              anchorY: yLogical,
              mode: "curl",
              readout: `Curl ${curlPct}%`,
              progress01: Math.max(0, Math.min(1, (fOv.curl + 1) / 2.2)),
            });
          }
          return { mode: "finger" };
        }
      }

      if (st.camera.locked) {
        showToast("Camera is locked (press L to unlock)");
        return { mode: "locked" };
      }
      undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), st];
      redoStackRef.current = [];
      syncUndoCounts();
      gestureActiveRef.current = true;
      enterInteractiveScale();
      return { mode: "camera" };
    },
    [
      applyNativeGizmoJson,
      commitState,
      enterInteractiveScale,
      hitTestGizmo,
      scheduleRender,
      setHoverInfoSafe,
      showToast,
      syncUndoCounts,
      updateFallbackHoverInfo,
    ]
  );

  const flushNativePointerMove = useCallback(() => {
    moveRafRef.current = null;
    if (stateRef.current.material.preset === "matcap") {
      pendingMoveRef.current = null;
      setHoverInfoSafe(null);
      return;
    }
    if (moveInFlightRef.current || !pendingMoveRef.current) {
      return;
    }
    const args = pendingMoveRef.current;
    pendingMoveRef.current = null;
    moveInFlightRef.current = true;
    void nativeGizmoPointerMove(
      stateRef.current,
      args.xLogical,
      args.yLogical,
      args.viewW,
      args.viewH,
      args.shiftHeld,
      args.altHeld,
      args.ctrlHeld
    )
      .then((res) => {
        if (!res) return;
        fallbackGizmoRef.current.hoveredLightIdx = res.hoverInfo.hoveredLightIdx;
        fallbackGizmoRef.current.draggingLightIdx = res.hoverInfo.draggingLightIdx;
        fallbackGizmoRef.current.selectedLightIdx = res.hoverInfo.selectedLightIdx;
        setHoverInfoSafe(res.hoverInfo);
        if (res.stateJson) applyNativeGizmoJson(res.stateJson);
        if (res.animating) fadeAnimatingRef.current = true;
        if (res.changed) {
          dirtyRef.current = true;
          scheduleRender();
        }
      })
      .catch(() => {})
      .finally(() => {
        moveInFlightRef.current = false;
        if (pendingMoveRef.current) {
          moveRafRef.current = window.requestAnimationFrame(flushNativePointerMove);
        }
      });
  }, [applyNativeGizmoJson, scheduleRender, setHoverInfoSafe]);

  const handleViewportPointerMove = useCallback(
    (
      xLogical: number,
      yLogical: number,
      viewW: number,
      viewH: number,
      shiftHeld: boolean,
      altHeld: boolean,
      ctrlHeld: boolean
    ) => {
      const st = stateRef.current;
      if (st.material.preset === "matcap") {
        pendingMoveRef.current = null;
        setHoverInfoSafe(null);
        return;
      }
      if (isTauriRuntime()) {
        pendingMoveRef.current = {
          xLogical,
          yLogical,
          viewW,
          viewH,
          shiftHeld,
          altHeld,
          ctrlHeld,
        };
        if (moveRafRef.current === null && !moveInFlightRef.current) {
          moveRafRef.current = window.requestAnimationFrame(flushNativePointerMove);
        }
        return;
      }

      const dragIdx = fallbackGizmoRef.current.draggingLightIdx;
      if (dragIdx >= 0 && lastDragPtRef.current) {
        const light = st.lighting.lights[dragIdx];
        if (!light) return;

        let azimuthDeg: number;
        let elevationDeg: number;
        if (fallbackDragAltRef.current || altHeld) {
          const minDim = Math.max(64, Math.min(viewW, viewH));
          const dxNorm = (xLogical - lastDragPtRef.current.x) / minDim;
          const dyNorm = (yLogical - lastDragPtRef.current.y) / minDim;
          const nextDir = arcballRotateLightDir(
            sphericalToDir(light.azimuth_deg, light.elevation_deg),
            st.camera.yaw_deg,
            st.camera.pitch_deg,
            dxNorm,
            dyNorm,
            st.camera.flip_h
          );
          const sph = dirToSpherical(nextDir, light.azimuth_deg);
          azimuthDeg = sph.azimuthDeg;
          elevationDeg = sph.elevationDeg;
        } else {
          const vp3d = computeViewport3dRect(
            viewW,
            viewH,
            st.reference.view_mode,
            st.reference.split_pos,
            Boolean(refImageRef.current)
          );
          const orbitR =
            Math.min(vp3d.w, vp3d.h) *
            0.32 *
            effectiveOrbitRadius(st.camera.distance, st.camera.focal_length_mm);
          const nextDir = directSphereLightDir(
            st.camera.yaw_deg,
            st.camera.pitch_deg,
            xLogical,
            yLogical,
            vp3d.x + vp3d.w * 0.5,
            vp3d.y + vp3d.h * 0.5,
            orbitR,
            st.camera.flip_h,
            fallbackDragBackRef.current
          );
          const sph = dirToSpherical(nextDir, light.azimuth_deg);
          azimuthDeg = sph.azimuthDeg;
          elevationDeg = sph.elevationDeg;
        }
        lastDragPtRef.current = { x: xLogical, y: yLogical };

        if (shiftHeld) {
          azimuthDeg = Math.round(azimuthDeg / 15) * 15;
          elevationDeg = Math.round(elevationDeg / 15) * 15;
        }
        commitState(
          (s) =>
            updateLightById(s, light.id, {
              azimuth_deg: azimuthDeg,
              elevation_deg: elevationDeg,
            }),
          false
        );
        updateFallbackHoverInfo(viewW, viewH);
        return;
      }

      const prevHover = fallbackGizmoRef.current.hoveredLightIdx;
      const nextHover = hitTestGizmo(xLogical, yLogical, viewW, viewH);
      fallbackGizmoRef.current.hoveredLightIdx = nextHover;
      if (prevHover !== nextHover) {
        updateFallbackHoverInfo(viewW, viewH);
        dirtyRef.current = true;
        scheduleRender();
      }
    },
    [commitState, flushNativePointerMove, hitTestGizmo, scheduleRender, updateFallbackHoverInfo]
  );

  const beginPoseGesture = useCallback(() => {
    if (poseGestureBaselineRef.current === null) {
      poseGestureBaselineRef.current = stateRef.current;
      gestureActiveRef.current = true;
    }
  }, []);

  const endPoseGesture = useCallback(() => {
    gestureActiveRef.current = false;
    const baseline = poseGestureBaselineRef.current;
    poseGestureBaselineRef.current = null;
    if (baseline) {
      const changed =
        JSON.stringify(baseline.asset.hand_pose) !==
        JSON.stringify(stateRef.current.asset.hand_pose);
      if (changed) {
        undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), baseline];
        redoStackRef.current = [];
        syncUndoCounts();
      }
    }
  }, [syncUndoCounts]);

  const handleSetHandParam = useCallback(
    (param: string, value: number, finger: HandFingerIndex | null = null) => {
      const isDiscrete =
        !gestureActiveRef.current &&
        (param === "mirror_left" || param === "anatomical_limits" || param === "pinned");
      commitState(
        (s) => ({
          ...s,
          asset: {
            ...s.asset,
            hand_pose: applyHandParamLocal(s.asset.hand_pose, param, value, finger),
          },
        }),
        isDiscrete
      );
    },
    [commitState]
  );

  const handleApplyHandPreset = useCallback(
    (presetId: HandPresetId) => {
      commitState((s) => ({
        ...s,
        asset: {
          ...s.asset,
          hand_pose: applyHandPresetLocal(s.asset.hand_pose, presetId),
        },
      }));
    },
    [commitState]
  );

  const handleResetHandPose = useCallback(() => {
    commitState((s) => ({
      ...s,
      asset: {
        ...s.asset,
        hand_pose: resetHandPoseLocal(s.asset.hand_pose),
      },
    }));
    showToast("Reset hand pose");
  }, [commitState, showToast]);

  const flushThumbIk = useCallback(() => {
    const ik = thumbIkDragRef.current;
    if (!ik.active || ik.inFlight || !ik.pending) {
      return;
    }
    const req = ik.pending;
    ik.pending = null;
    ik.inFlight = true;
    const dragAnchor = activeFingerDragRef.current;

    void solveThumbIkDrag(
      stateRef.current,
      req.cursorX,
      req.cursorY,
      req.viewW,
      req.viewH,
      req.shiftHeld,
      req.depthOffset,
      ik.anchorDepth
    )
      .then((res) => {
        if (!res || !thumbIkDragRef.current.active) {
          return;
        }
        if (thumbIkDragRef.current.anchorDepth === null) {
          thumbIkDragRef.current.anchorDepth = res.tipViewDepth;
        }
        const parsed = normalizeLegacyState(JSON.parse(res.stateJson) as HeliodonState);
        commitState(
          (s) => ({
            ...s,
            asset: {
              ...s.asset,
              hand_pose: parsed.asset.hand_pose,
            },
          }),
          false
        );
        const snapNames = ["Thumb", "Index", "Middle", "Ring", "Pinky"] as const;
        const readout =
          res.snappedFinger !== null
            ? `Pinch · ${snapNames[res.snappedFinger]}`
            : req.shiftHeld
              ? "IK · Depth"
              : "IK · Thumb";
        setFingerDragVisual({
          finger: 0,
          anchorX: dragAnchor?.anchorX ?? req.cursorX,
          anchorY: dragAnchor?.anchorY ?? req.cursorY,
          targetX: res.targetScreen[0],
          targetY: res.targetScreen[1],
          snapped: res.snappedFinger !== null,
          mode: "ik",
          readout,
          progress01: 0,
        });
      })
      .catch(() => {})
      .finally(() => {
        thumbIkDragRef.current.inFlight = false;
        if (thumbIkDragRef.current.active && thumbIkDragRef.current.pending) {
          flushThumbIk();
        }
      });
  }, [commitState]);

  const handleFingerDragMove = useCallback(
    (
      dxPx: number,
      dyPx: number,
      xLogical: number,
      yLogical: number,
      viewW: number,
      viewH: number,
      shiftHeld: boolean
    ) => {
      const drag = activeFingerDragRef.current;
      if (!drag) return;

      if (drag.finger === 0 && isTauriRuntime()) {
        const ik = thumbIkDragRef.current;
        ik.active = true;
        let cursorX = xLogical;
        let cursorY = yLogical;
        if (shiftHeld) {
          if (!ik.shiftAnchor) {
            ik.shiftAnchor = { x: xLogical, y: yLogical };
          }
          ik.depthOffset += dyPx * 0.0045;
          cursorX = ik.shiftAnchor.x;
          cursorY = ik.shiftAnchor.y;
        } else {
          ik.shiftAnchor = null;
        }
        ik.pending = {
          cursorX,
          cursorY,
          viewW,
          viewH,
          shiftHeld,
          depthOffset: ik.depthOffset,
        };
        flushThumbIk();
        return;
      }

      const curPose = stateRef.current.asset.hand_pose;
      if (shiftHeld) {
        if (drag.finger === 0) {
          const nextOpp = applyHandParamLocal(
            curPose,
            "thumb_opposition",
            curPose.thumb_opposition + dxPx * 0.005,
            null
          );
          commitState(
            (s) => ({ ...s, asset: { ...s.asset, hand_pose: nextOpp } }),
            false
          );
          setFingerDragVisual({
            finger: drag.finger,
            anchorX: drag.anchorX,
            anchorY: drag.anchorY,
            mode: "opposition",
            readout: `Opp ${Math.round(nextOpp.thumb_opposition * 100)}%`,
            progress01: Math.max(0, Math.min(1, nextOpp.thumb_opposition)),
          });
        } else {
          const nextSplay = applyHandParamLocal(
            curPose,
            "splay",
            curPose.fingers[drag.finger].splay + dxPx * 0.22,
            drag.finger
          );
          const splayDeg = nextSplay.fingers[drag.finger].splay;
          commitState(
            (s) => ({ ...s, asset: { ...s.asset, hand_pose: nextSplay } }),
            false
          );
          setFingerDragVisual({
            finger: drag.finger,
            anchorX: drag.anchorX,
            anchorY: drag.anchorY,
            mode: "splay",
            readout: `Splay ${Math.round(splayDeg)}°`,
            progress01: Math.max(0, Math.min(1, (splayDeg + 20) / 40)),
          });
        }
      } else {
        const nextCurl = applyHandParamLocal(
          curPose,
          "curl",
          curPose.fingers[drag.finger].curl + dyPx * 0.006,
          drag.finger
        );
        const curlVal = nextCurl.fingers[drag.finger].curl;
        commitState(
          (s) => ({ ...s, asset: { ...s.asset, hand_pose: nextCurl } }),
          false
        );
        setFingerDragVisual({
          finger: drag.finger,
          anchorX: drag.anchorX,
          anchorY: drag.anchorY,
          mode: "curl",
          readout: `Curl ${Math.round(curlVal * 100)}%`,
          progress01: Math.max(0, Math.min(1, (curlVal + 1) / 2.2)),
        });
      }
    },
    [commitState, flushThumbIk]
  );

  const flushTransformDrag = useCallback(() => {
    const drag = activeTransformDragRef.current;
    if (!drag || drag.inFlight || !drag.pending || !isTauriRuntime()) {
      return;
    }
    const req = drag.pending;
    drag.pending = null;
    drag.inFlight = true;
    void transformDragMoveNative(stateRef.current, req.x, req.y, req.w, req.h, req.shiftHeld)
      .then((res) => {
        if (res?.changed && res.stateJson) {
          const parsed = normalizeLegacyState(JSON.parse(res.stateJson) as HeliodonState);
          stateRef.current = parsed;
          setState(parsed);
          dirtyRef.current = true;
          scheduleRender();
        }
      })
      .catch(() => {})
      .finally(() => {
        const cur = activeTransformDragRef.current;
        if (cur) {
          cur.inFlight = false;
          if (cur.pending) {
            flushTransformDrag();
          }
        }
      });
  }, [scheduleRender]);

  const handleTransformDragMove = useCallback(
    (
      xLogical: number,
      yLogical: number,
      viewW: number,
      viewH: number,
      shiftHeld: boolean
    ) => {
      const drag = activeTransformDragRef.current;
      if (!drag) return;
      if (isTauriRuntime()) {
        drag.pending = { x: xLogical, y: yLogical, w: viewW, h: viewH, shiftHeld };
        flushTransformDrag();
        return;
      }
      const dx = xLogical - drag.startX;
      const dy = yLogical - drag.startY;
      const ax = Math.max(0, Math.min(2, drag.axis));
      const base = drag.startSlot;
      commitState((s) => {
        const slots = materializeSceneSlots(s);
        const target = slots[drag.slotIdx];
        if (!target) return s;
        let updated: SceneSlotState = { ...target };
        if (drag.mode === "move") {
          const pos: [number, number, number] = [...base.position];
          const deltaWorld = (ax === 1 ? -dy : dx) * (shiftHeld ? 0.0025 : 0.006);
          pos[ax] = Math.max(-4, Math.min(4, Number((base.position[ax] + deltaWorld).toFixed(3))));
          updated = { ...updated, position: pos };
        } else if (drag.mode === "rotate") {
          const rot: [number, number, number] = [...base.rotation_deg];
          const deltaDeg = (dx - dy * 0.5) * (shiftHeld ? 0.25 : 0.65);
          rot[ax] = Number((base.rotation_deg[ax] + deltaDeg).toFixed(1));
          updated = { ...updated, rotation_deg: rot };
        } else if (drag.mode === "scale") {
          const factor = Math.exp((dx - dy) * (shiftHeld ? 0.002 : 0.005));
          updated = {
            ...updated,
            scale: Math.max(0.2, Math.min(4.0, Number((base.scale * factor).toFixed(3)))),
          };
        }
        slots[drag.slotIdx] = updated;
        return {
          ...s,
          asset: { ...s.asset, asset_id: syncSlot0ToLegacyAsset(s, slots) },
          scene_slots: slots,
        };
      }, false);
    },
    [commitState, flushTransformDrag]
  );

  const handleViewportClick = useCallback(
    (xLogical: number, yLogical: number, viewW: number, viewH: number) => {
      const st = stateRef.current;
      if (st.ui.mode !== "advanced") {
        return;
      }
      if (isTauriRuntime()) {
        void pickSceneSlotNative(st, xLogical, yLogical, viewW, viewH)
          .then((picked) => {
            if (picked >= 0 && picked < 4) {
              const slots = resolveSceneSlots(stateRef.current);
              if (slots[picked]?.enabled) {
                commitState((s) => ({ ...s, active_slot: picked }), false);
              }
            } else if (stateRef.current.transform_mode !== "none") {
              commitState((s) => ({ ...s, transform_mode: "none" }), false);
            }
          })
          .catch(() => {});
        return;
      }
      const picked = hitTestFallbackSlot(
        st,
        xLogical,
        yLogical,
        viewW,
        viewH,
        Boolean(refImageRef.current)
      );
      if (picked >= 0 && picked < 4) {
        commitState((s) => ({ ...s, active_slot: picked }), false);
      } else if (st.transform_mode !== "none") {
        commitState((s) => ({ ...s, transform_mode: "none" }), false);
      }
    },
    [commitState]
  );

  const handleViewportPointerUp = useCallback(() => {
    const wasTransformDrag = activeTransformDragRef.current !== null;
    activeTransformDragRef.current = null;
    const wasGizmoOrFinger =
      fallbackGizmoRef.current.draggingLightIdx >= 0 || activeFingerDragRef.current !== null;
    activeFingerDragRef.current = null;
    thumbIkDragRef.current.active = false;
    thumbIkDragRef.current.pending = null;
    thumbIkDragRef.current.shiftAnchor = null;
    setFingerDragVisual(null);
    endPoseGesture();
    gestureActiveRef.current = false;
    fallbackGizmoRef.current.draggingLightIdx = -1;
    fallbackGizmoRef.current.scrollGaugeActive = false;
    fallbackDragAltRef.current = false;
    lastDragPtRef.current = null;
    pendingMoveRef.current = null;
    if (stateRef.current.sync_meta.live_sync_enabled) {
      void writeSessionSync(stateRef.current).catch(() => {});
    }
    if (wasTransformDrag && isTauriRuntime()) {
      void transformDragEndNative(stateRef.current)
        .then((res) => {
          if (res?.stateJson) {
            const parsed = normalizeLegacyState(JSON.parse(res.stateJson) as HeliodonState);
            stateRef.current = parsed;
            setState(parsed);
          }
          dirtyRef.current = true;
          scheduleRender();
        })
        .catch(() => {});
    }
    if (wasGizmoOrFinger && isTauriRuntime()) {
      const rect = canvasRef.current?.getBoundingClientRect();
      void nativeGizmoPointerUp(stateRef.current, rect?.width || 640, rect?.height || 480)
        .then((res) => {
          if (res) setHoverInfoSafe(res.hoverInfo);
          if (res?.animating) fadeAnimatingRef.current = true;
          dirtyRef.current = true;
          scheduleRender();
        })
        .catch(() => {});
    }
    scheduleFullResSettle(120);
  }, [endPoseGesture, scheduleFullResSettle, scheduleRender, setHoverInfoSafe]);

  const handleViewportWheel = useCallback(
    (deltaY: number, xLogical: number, yLogical: number, viewW: number, viewH: number) => {
      const steps = -Math.sign(deltaY);
      const dragOrHover =
        fallbackGizmoRef.current.draggingLightIdx >= 0
          ? fallbackGizmoRef.current.draggingLightIdx
          : hitTestGizmo(xLogical, yLogical, viewW, viewH);

      if (dragOrHover >= 0 && stateRef.current.ui.gizmos_visible) {
        fallbackGizmoRef.current.scrollGaugeActive = true;
        if (isTauriRuntime()) {
          void nativeGizmoScrollIntensity(stateRef.current, steps, viewW, viewH)
            .then((res) => {
              if (res?.stateJson) applyNativeGizmoJson(res.stateJson);
              if (res) setHoverInfoSafe(res.hoverInfo);
            })
            .catch(() => {});
        } else {
          const light = stateRef.current.lighting.lights[dragOrHover];
          if (light) {
            commitState((s) =>
              updateLightById(s, light.id, {
                intensity: Math.max(0, Math.min(20, light.intensity + steps * 0.15)),
              })
            );
            updateFallbackHoverInfo(viewW, viewH);
          }
        }
        return;
      }

      if (stateRef.current.camera.locked) {
        showToast("Camera is locked (press L to unlock)");
        return;
      }
      if (wheelUndoTimerRef.current === null) {
        const snapshot = stateRef.current;
        undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), snapshot];
        redoStackRef.current = [];
        syncUndoCounts();
      } else {
        window.clearTimeout(wheelUndoTimerRef.current);
      }
      wheelUndoTimerRef.current = window.setTimeout(() => {
        wheelUndoTimerRef.current = null;
      }, 350);

      enterInteractiveScale();
      const clampedDelta = Math.max(-180, Math.min(180, deltaY));
      const factor = Math.pow(0.9985, -clampedDelta);
      commitState(
        (s) => ({
          ...s,
          camera: {
            ...s.camera,
            distance: Math.max(1.5, Math.min(18, s.camera.distance * factor)),
          },
        }),
        false
      );
      scheduleFullResSettle(120);
    },
    [
      applyNativeGizmoJson,
      commitState,
      enterInteractiveScale,
      hitTestGizmo,
      scheduleFullResSettle,
      setHoverInfoSafe,
      showToast,
      syncUndoCounts,
      updateFallbackHoverInfo,
    ]
  );

  const handlePickPixelAt = useCallback(
    (xLogical: number, yLogical: number, viewW: number, viewH: number, commit = false) => {
      const c = canvasRef.current;
      const cached = lastFrameRef.current;
      const targetW = cached?.width ?? c?.width ?? 0;
      const targetH = cached?.height ?? c?.height ?? 0;
      if (targetW <= 0 || targetH <= 0) return;
      const sx = Math.floor((xLogical / Math.max(1, viewW)) * targetW);
      const sy = Math.floor((yLogical / Math.max(1, viewH)) * targetH);
      if (commit) {
        setEyedropperActive(false);
      }
      const px = cached
        ? pickPixelFromRgbaBuffer(cached.rgba, cached.width, cached.height, sx, sy)
        : c
          ? pickPixelFromCanvas(c, sx, sy)
          : null;
      if (px) {
        setPickedPixel(px);
        if (commit) showToast(`Picked ${px.hex}`);
      }
    },
    [showToast]
  );

  const handleApplyClassic = useCallback(
    (presetId: string) => {
      const spec = CLASSIC_KEY_RIG[presetId];
      if (!spec) return;
      commitState((s) =>
        applyWarmKeyCoolBounce({
          ...s,
          lighting: {
            ...s.lighting,
            active_preset_id: presetId,
            lights: s.lighting.lights.map((l, i) =>
              i === 0
                ? { ...l, ...spec, color_mode: "kelvin", tint_rgb: [1, 1, 1] }
                : l
            ),
          },
        })
      );
    },
    [commitState]
  );

  const handleUpdateLight = useCallback(
    (lightId: string, patch: Partial<LightEntry>) => {
      commitState((s) => applyWarmKeyCoolBounce(updateLightById(s, lightId, patch)));
    },
    [commitState]
  );

  const handleToggleWarmKeyCoolBounce = useCallback(
    (enabled: boolean) => {
      commitState((s) =>
        applyWarmKeyCoolBounce({
          ...s,
          lighting: {
            ...s.lighting,
            warm_key_cool_bounce_lock: enabled,
          },
        })
      );
    },
    [commitState]
  );

  const handleUploadGoboPng = useCallback(
    (file: File) => {
      void importGoboPngBytes(file)
        .then((assetId) => {
          commitState((s) => ({
            ...s,
            lighting: {
              ...s.lighting,
              gobo_mode: "custom",
              gobo_asset_id: assetId,
            },
          }));
          showToast(`Loaded Gobo PNG: ${file.name}`);
        })
        .catch((err: unknown) => {
          showToast(err instanceof Error ? err.message : "Failed to load Gobo PNG");
        });
    },
    [commitState, showToast]
  );

  const handleClearGoboPng = useCallback(() => {
    void clearGoboPng()
      .then(() => {
        commitState((s) => ({
          ...s,
          lighting: {
            ...s.lighting,
            gobo_mode: s.lighting.gobo_mode === "custom" ? "off" : s.lighting.gobo_mode,
            gobo_asset_id: null,
          },
        }));
        showToast("Cleared custom Gobo PNG");
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "Failed to clear Gobo PNG");
      });
  }, [commitState, showToast]);

  const handleUploadMatcapPng = useCallback(
    (file: File) => {
      void importMatcapPngBytes(file)
        .then((assetId) => {
          commitState((s) => ({
            ...s,
            material: {
              ...s.material,
              preset: "matcap",
              matcap_asset_id: assetId,
            },
          }));
          showToast(`Loaded MatCap PNG: ${file.name}`);
        })
        .catch((err: unknown) => {
          showToast(err instanceof Error ? err.message : "Failed to load MatCap PNG");
        });
    },
    [commitState, showToast]
  );

  const handleClearMatcapPng = useCallback(() => {
    void clearMatcapPng()
      .then(() => {
        commitState((s) => ({
          ...s,
          material: {
            ...s.material,
            matcap_asset_id: null,
          },
        }));
        showToast("Restored built-in MatCap sphere");
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "Failed to clear MatCap PNG");
      });
  }, [commitState, showToast]);

  const handleImportPngCardFile = useCallback(
    (file: File) => {
      if (file.size === 0 || file.size > 32 * 1024 * 1024) {
        showToast("PNG file must be between 1 byte and 32 MiB");
        return;
      }
      void file
        .arrayBuffer()
        .then((buf) => parsePngStateBytes(new Uint8Array(buf)))
        .then((restored) => {
          if (!restored) {
            showToast("PNG contains no Heliodon scene card");
            return;
          }
          commitState((s) =>
            normalizeLegacyState({
              ...restored,
              ui: {
                ...restored.ui,
                theme: s.ui.theme,
                mode: s.ui.mode,
              },
            })
          );
          if (restored.lighting.active_preset_id === null && restored.lighting.warm_key_cool_bounce_lock) {
            commitState((s) => applyWarmKeyCoolBounce(s), false);
          }
          showToast(`Restored scene from PNG Preset Card (${file.name})`);
        })
        .catch((err: unknown) => {
          showToast(err instanceof Error ? err.message : "Failed to parse PNG Preset Card");
        });
    },
    [commitState, showToast]
  );

  const handleRemoveLight = useCallback(
    (lightId: string) => {
      commitState((s) => {
        if (s.lighting.lights.length <= 1) return s;
        return {
          ...s,
          lighting: {
            ...s.lighting,
            lights: s.lighting.lights.filter((l) => l.id !== lightId),
          },
        };
      });
    },
    [commitState]
  );

  const handleSelectMaterial = useCallback(
    (preset: MaterialPreset) => {
      const defaults = MATERIAL_DEFAULTS[preset];
      commitState((s) => ({
        ...s,
        material: { ...s.material, preset, ...defaults },
      }));
    },
    [commitState]
  );

  const handleSelectAsset = useCallback(
    (assetId: string) => {
      const targetSlotIdx =
        stateRef.current.ui.mode === "advanced"
          ? Math.max(0, Math.min(3, stateRef.current.active_slot ?? 0))
          : 0;
      const defaultOffsets: ReadonlyArray<[number, number, number]> = [
        [0, 0, 0],
        [0.85, 0, 0],
        [-0.85, 0, 0],
        [0, 0, -0.85],
      ];
      commitState((s) => {
        const slots = materializeSceneSlots(s);
        const cur = slots[targetSlotIdx];
        const wasEmpty = !cur.enabled;
        slots[targetSlotIdx] = {
          ...cur,
          enabled: true,
          asset_id: assetId,
          label: slotShortLabel(assetId),
          position:
            wasEmpty &&
            cur.position[0] === 0 &&
            cur.position[1] === 0 &&
            cur.position[2] === 0
              ? [...defaultOffsets[targetSlotIdx]]
              : cur.position,
        };
        return {
          ...s,
          active_slot: targetSlotIdx,
          asset: { ...s.asset, asset_id: syncSlot0ToLegacyAsset(s, slots) },
          scene_slots: slots,
        };
      });
      if (isTauriRuntime()) {
        void loadSlotBuiltinAsset(targetSlotIdx, assetId).catch(() => {});
      }
    },
    [commitState]
  );

  const handleSelectSlot = useCallback(
    (slotIdx: number) => {
      const idx = Math.max(0, Math.min(3, slotIdx));
      commitState((s) => ({ ...s, active_slot: idx }), false);
    },
    [commitState]
  );

  const handleClearSlot = useCallback(
    (slotIdx: number) => {
      const idx = Math.max(0, Math.min(3, slotIdx));
      commitState((s) => {
        const slots = materializeSceneSlots(s);
        const activeCount = slots.filter((sl) => sl.enabled).length;
        if (activeCount <= 1 && slots[idx]?.enabled) {
          return s;
        }
        slots[idx] = createEmptySceneSlot(idx);
        const fallbackActive =
          s.active_slot === idx
            ? slots.find((sl) => sl.enabled)?.slot_index ?? 0
            : s.active_slot;
        return {
          ...s,
          active_slot: fallbackActive,
          asset: { ...s.asset, asset_id: syncSlot0ToLegacyAsset(s, slots) },
          scene_slots: slots,
        };
      });
      if (isTauriRuntime()) {
        void clearSlotNative(idx).catch(() => {});
      }
    },
    [commitState]
  );

  const handleUpdateSlotTransform = useCallback(
    (
      patch: Partial<Pick<SceneSlotState, "position" | "rotation_deg" | "scale">>,
      pushUndo = true
    ) => {
      commitState((s) => {
        const idx = Math.max(0, Math.min(3, s.active_slot ?? 0));
        const slots = materializeSceneSlots(s);
        const cur = slots[idx];
        if (!cur || !cur.enabled) return s;
        slots[idx] = { ...cur, ...patch };
        return {
          ...s,
          asset: { ...s.asset, asset_id: syncSlot0ToLegacyAsset(s, slots) },
          scene_slots: slots,
        };
      }, pushUndo);
    },
    [commitState]
  );

  const handleResetSlotTransform = useCallback(() => {
    commitState((s) => {
      const idx = Math.max(0, Math.min(3, s.active_slot ?? 0));
      const slots = materializeSceneSlots(s);
      const cur = slots[idx];
      if (!cur || !cur.enabled) return s;
      slots[idx] = {
        ...cur,
        position: [0, 0, 0],
        rotation_deg: [0, 0, 0],
        scale: 1,
      };
      return {
        ...s,
        asset: { ...s.asset, asset_id: syncSlot0ToLegacyAsset(s, slots) },
        scene_slots: slots,
      };
    });
    showToast("Reset slot transform");
  }, [commitState, showToast]);

  const handleSetSlotSocket = useCallback(
    (socket: HandSocketKind) => {
      commitState((s) => {
        const idx = Math.max(0, Math.min(3, s.active_slot ?? 0));
        const slots = materializeSceneSlots(s);
        const cur = slots[idx];
        if (!cur || !cur.enabled) return s;
        const handSlotIdx = findHandHostSlot(s);
        slots[idx] = {
          ...cur,
          attach_socket: socket,
          socket_host_slot: socket !== "none" ? handSlotIdx : null,
          position: socket !== "none" ? [0, 0, 0] : cur.position,
        };
        return {
          ...s,
          asset: { ...s.asset, asset_id: syncSlot0ToLegacyAsset(s, slots) },
          scene_slots: slots,
        };
      });
    },
    [commitState]
  );

  const handleSelectHoldingProp = useCallback(
    (propId: HoldingPropOption) => {
      const propMeta = PROP_MODELS.find((p) => p.id === propId) ?? null;
      let loadedSlotIdx: number | null = null;
      let clearedSlotIdx: number | null = null;
      commitState((s) => {
        const slots = materializeSceneSlots(s);
        const handSlotIdx = findHandHostSlot(s);
        const existingProp = slots.find((sl) => sl.enabled && isPropAsset(sl.asset_id ?? ""));
        if (propId === "none") {
          if (existingProp) {
            clearedSlotIdx = existingProp.slot_index;
            slots[existingProp.slot_index] = createEmptySceneSlot(existingProp.slot_index);
          }
          return {
            ...s,
            asset: { ...s.asset, asset_id: syncSlot0ToLegacyAsset(s, slots) },
            scene_slots: slots,
            active_slot:
              s.active_slot === clearedSlotIdx && handSlotIdx !== null
                ? handSlotIdx
                : s.active_slot,
          };
        }
        const target =
          existingProp ??
          slots.find((sl) => !sl.enabled) ??
          slots.find((sl) => sl.slot_index !== handSlotIdx) ??
          slots[1];
        const targetIdx = target.slot_index;
        loadedSlotIdx = targetIdx;
        const socket: HandSocketKind =
          propMeta?.defaultSocket ?? (propId === "prop_pen" ? "pinch" : "palm");
        slots[targetIdx] = {
          ...target,
          enabled: true,
          asset_id: propId,
          label: slotShortLabel(propId),
          attach_socket: handSlotIdx !== null ? socket : "none",
          socket_host_slot: handSlotIdx,
          position: handSlotIdx !== null ? [0, 0, 0] : [0.45, 0, 0],
          rotation_deg: [0, 0, 0],
          scale: 1,
        };
        const nextPose = propMeta
          ? applyHandPresetLocal(s.asset.hand_pose, propMeta.recommendedPreset)
          : s.asset.hand_pose;
        return {
          ...s,
          asset: {
            ...s.asset,
            asset_id: syncSlot0ToLegacyAsset(s, slots),
            hand_pose: nextPose,
          },
          scene_slots: slots,
        };
      });
      if (isTauriRuntime()) {
        if (clearedSlotIdx !== null) {
          void clearSlotNative(clearedSlotIdx).catch(() => {});
        } else if (loadedSlotIdx !== null && propId !== "none") {
          void loadSlotBuiltinAsset(loadedSlotIdx, propId).catch(() => {});
        }
      }
      if (propMeta) {
        showToast(`Holding ${propMeta.label} (${propMeta.defaultSocket})`);
      } else {
        showToast("Cleared held prop");
      }
    },
    [commitState, showToast]
  );

  const handleSaveCustomHandPose = useCallback(
    (name: string) => {
      void saveCustomHandPose(name, stateRef.current.asset.hand_pose)
        .then((saved) => {
          setCustomHandPoses((prev) =>
            [...prev.filter((p) => p.id !== saved.id), saved].sort((a, b) =>
              a.name.localeCompare(b.name)
            )
          );
          showToast(`Saved pose "${saved.name}"`);
        })
        .catch((err: unknown) => {
          showToast(err instanceof Error ? err.message : "Failed to save hand pose");
        });
    },
    [showToast]
  );

  const handleApplyCustomHandPose = useCallback(
    (pose: HandPoseState, name: string) => {
      commitState((s) => ({
        ...s,
        asset: { ...s.asset, hand_pose: pose },
      }));
      showToast(`Applied pose "${name}"`);
    },
    [commitState, showToast]
  );

  const handleDeleteCustomHandPose = useCallback(
    (poseId: string) => {
      void deleteCustomHandPose(poseId)
        .then(() => {
          setCustomHandPoses((prev) => prev.filter((p) => p.id !== poseId));
          showToast("Deleted custom pose");
        })
        .catch((err: unknown) => {
          showToast(err instanceof Error ? err.message : "Failed to delete pose");
        });
    },
    [showToast]
  );

  const handleToggleAtelierBridge = useCallback(
    (enabled: boolean) => {
      commitState(
        (s) => ({
          ...s,
          sync_meta: { ...s.sync_meta, live_sync_enabled: enabled },
        }),
        false
      );
      const nextSettings: AppSettings = {
        ...settingsRef.current,
        liveSyncEnabled: enabled,
      };
      setSettings(nextSettings);
      scheduleSaveSettings(nextSettings);
      showToast(enabled ? "Atelier Bridge enabled" : "Atelier Bridge paused");
    },
    [commitState, scheduleSaveSettings, showToast]
  );

  const handleSetTransformMode = useCallback(
    (mode: TransformToolMode) => {
      commitState((s) => ({ ...s, transform_mode: mode }), false);
    },
    [commitState]
  );

  const handleImportMeshFile = (file: File) => {
    const curSettings = settingsRef.current;
    const targetSlotIdx =
      stateRef.current.ui.mode === "advanced"
        ? Math.max(0, Math.min(3, stateRef.current.active_slot ?? 0))
        : 0;
    setImportingMesh(true);
    void importMeshBytes(
      file,
      curSettings.autoOptimizeModels,
      curSettings.maxModelTris,
      targetSlotIdx
    )
      .then((res) => {
        setLastMeshReport(res.optimizationReport ?? null);
        commitState((s) => {
          const slots = materializeSceneSlots(s);
          const cur = slots[targetSlotIdx];
          slots[targetSlotIdx] = {
            ...cur,
            enabled: true,
            asset_id: res.assetId,
            label: slotShortLabel(res.assetId, file.name),
          };
          return {
            ...s,
            active_slot: targetSlotIdx,
            asset: { ...s.asset, asset_id: syncSlot0ToLegacyAsset(s, slots) },
            scene_slots: slots,
          };
        });
        refreshUserModels();
        if (res.optimizationReport?.was_decimated) {
          const r = res.optimizationReport;
          showToast(
            `Optimized ${file.name}: ${r.original_tris.toLocaleString()} -> ${r.final_tris.toLocaleString()} tris`
          );
        } else {
          showToast(
            isTauriRuntime()
              ? `Imported ${file.name} (${res.vertexCount.toLocaleString()} vertices)`
              : `Loaded ${file.name} preview (run desktop app for native GLB/FBX geometry)`
          );
        }
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "Failed to import mesh");
      })
      .finally(() => {
        setImportingMesh(false);
      });
  };

  const handleDeleteUserModel = (assetId: string) => {
    void deleteUserModel(assetId)
      .then(() => {
        refreshUserModels();
        if (stateRef.current.asset.asset_id === assetId) {
          handleSelectAsset("model1");
        }
        showToast("Removed imported model");
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "Failed to remove model");
      });
  };

  const handleImportHdriFile = (file: File) => {
    void importHdriBytes(file)
      .then((label) => {
        setCustomHdriName(label);
        commitState((s) => ({
          ...s,
          lighting: {
            ...s.lighting,
            hdri: { ...s.lighting.hdri, source: "custom", custom_path: label },
          },
        }));
        showToast(`Loaded custom HDRI: ${label}`);
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "Failed to import .hdr");
      });
  };

  const handleUpdateGuides = useCallback(
    (patch: Partial<GuidesState>, pushUndo = true) => {
      commitState(
        (s) => ({
          ...s,
          guides: { ...s.guides, ...patch },
        }),
        pushUndo
      );
    },
    [commitState]
  );

  const handleUpdateReference = useCallback(
    (patch: Partial<ReferencePhotoState>, pushUndo = true) => {
      if (patch.view_mode === "off") {
        setPinModeActive(false);
        setPinHighlightUv(null);
        setPinShadowUv(null);
      }
      commitState(
        (s) => ({
          ...s,
          reference: { ...s.reference, ...patch },
        }),
        pushUndo
      );
    },
    [commitState]
  );

  const handleLoadRefPhotoFile = useCallback(
    (file: File, fromDrop = false) => {
      void decodeImageFileToRgba8(file, 2048)
        .then(async (decoded) => {
          await loadRefPhotoRgba8(decoded.rgba, decoded.width, decoded.height);
          refImageRef.current = decoded;
          setRefPhotoName(file.name);
          setRefLowConfidence(false);
          setPinHighlightUv(null);
          setPinShadowUv(null);
          const switchedFromSimple = stateRef.current.ui.mode === "simple";
          commitState((s) => ({
            ...s,
            ui: switchedFromSimple ? { ...s.ui, mode: "advanced" } : s.ui,
            reference: {
              ...s.reference,
              view_mode:
                fromDrop || s.reference.view_mode === "off"
                  ? "diptych"
                  : s.reference.view_mode,
              pan_xy: [0, 0],
              zoom: 1.0,
            },
          }));
          showToast(
            switchedFromSimple
              ? `Loaded Ref Photo: ${file.name} (switched to Advanced)`
              : `Loaded Ref Photo: ${file.name}`
          );
        })
        .catch((err: unknown) => {
          showToast(err instanceof Error ? err.message : "Failed to load reference photo");
        });
    },
    [commitState, showToast]
  );

  const handleClearRefPhoto = useCallback(() => {
    void clearRefPhoto()
      .catch(() => {})
      .finally(() => {
        refImageRef.current = null;
        setRefPhotoName(null);
        setRefLowConfidence(false);
        setPinModeActive(false);
        setPinHighlightUv(null);
        setPinShadowUv(null);
        commitState((s) => ({
          ...s,
          reference: {
            ...s.reference,
            view_mode: "off",
            pan_xy: [0, 0],
            zoom: 1.0,
          },
        }));
        showToast("Cleared reference photo");
      });
  }, [commitState, showToast]);

  const handleResetRefPanZoom = useCallback(() => {
    commitState((s) => ({
      ...s,
      reference: { ...s.reference, pan_xy: [0, 0], zoom: 1.0 },
    }));
  }, [commitState]);

  const handleMatchLightAndNotan = useCallback(() => {
    const img = refImageRef.current;
    void analyzeRefPhotoLighting(
      img ? { rgba: img.rgba, width: img.width, height: img.height } : null
    )
      .then((a) => {
        setRefLowConfidence(a.confidence < 0.25);
        const toHex = (rgb: [number, number, number]) =>
          `#${rgb.map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, "0").toUpperCase()).join("")}`;
        const skyHex = toHex(a.fill_color_srgb);
        const gndHex = toHex(a.ambient_color_srgb);
        commitState((s) => {
          const lights = [...s.lighting.lights];
          if (lights.length > 0) {
            lights[0] = {
              ...lights[0],
              kelvin: a.key_kelvin,
              intensity: a.key_intensity,
              color_mode: "kelvin",
              tint_rgb: [1, 1, 1],
            };
          }
          const fillIdx = lights.findIndex((l, i) => i > 0 && l.kind === "fill");
          if (fillIdx >= 0) {
            lights[fillIdx] = {
              ...lights[fillIdx],
              kelvin: a.fill_kelvin,
              intensity: a.fill_intensity,
              color_mode: "kelvin",
              tint_rgb: [1, 1, 1],
            };
          } else if (lights.length < 4) {
            lights.push({
              id: `fill_${lights.length + 1}`,
              kind: "fill",
              azimuth_deg: -55,
              elevation_deg: 18,
              distance: 2.5,
              intensity: a.fill_intensity,
              kelvin: a.fill_kelvin,
              color_mode: "kelvin",
              tint_rgb: [1, 1, 1],
              area_size: [1.5, 1.5],
              enabled: true,
              muted: false,
              solo: false,
              casts_shadow: false,
            });
          }
          return {
            ...s,
            lighting: {
              ...s.lighting,
              active_preset_id: null,
              lights,
              hemisphere: {
                ...s.lighting.hemisphere,
                enabled: true,
                sky_hex: skyHex,
                ground_hex: gndHex,
                intensity: a.ambient_intensity,
              },
              hdri: {
                ...s.lighting.hdri,
                intensity: Math.max(0.1, Math.min(1.5, a.ambient_intensity)),
              },
            },
            value_study: {
              ...s.value_study,
              notan_threshold_bias: a.notan_threshold_bias,
            },
          };
        });
        showToast(
          a.confidence < 0.25
            ? `Matched Key ${a.key_kelvin}K (low tonal contrast)`
            : `Matched Light (${a.key_kelvin}K) & Notan Bias`
        );
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "Failed to match reference lighting");
      });
  }, [commitState, showToast]);

  const handleTogglePinMode = useCallback(() => {
    setPinModeActive((prev) => {
      const next = !prev;
      if (!next) {
        setPinHighlightUv(null);
        setPinShadowUv(null);
      } else {
        showToast("Click Highlight then Shadow on reference photo");
      }
      return next;
    });
  }, [showToast]);

  const handlePlaceRefPin = useCallback(
    (u: number, v: number) => {
      if (!pinHighlightUv || pinShadowUv) {
        setPinHighlightUv([u, v]);
        setPinShadowUv(null);
        return;
      }
      const hUv = pinHighlightUv;
      const sUv: [number, number] = [u, v];
      setPinShadowUv(sUv);
      const st = stateRef.current;
      // Pass raw screen-space panel UV; core handles flip_h internally without double-mirroring.
      void estimateKeyFromRefPins(
        st,
        hUv[0],
        hUv[1],
        sUv[0],
        sUv[1],
        st.reference.light_is_rim
      )
        .then((est) => {
          commitState((s) => {
            const keyId = s.lighting.lights[0]?.id;
            if (!keyId) return s;
            return updateLightById(s, keyId, {
              azimuth_deg: est.azimuthDeg,
              elevation_deg: est.elevationDeg,
            });
          });
          showToast(
            `Pinned Key ${Math.round(est.azimuthDeg)}° az · ${Math.round(est.elevationDeg)}° el`
          );
        })
        .catch(() => {});
    },
    [commitState, pinHighlightUv, pinShadowUv, showToast]
  );

  const handleToggleRefRim = useCallback(
    (isRim: boolean) => {
      commitState((s) => ({
        ...s,
        reference: { ...s.reference, light_is_rim: isRim },
      }));
      if (pinModeActive && pinHighlightUv && pinShadowUv) {
        const nextState: HeliodonState = {
          ...stateRef.current,
          reference: { ...stateRef.current.reference, light_is_rim: isRim },
        };
        void estimateKeyFromRefPins(
          nextState,
          pinHighlightUv[0],
          pinHighlightUv[1],
          pinShadowUv[0],
          pinShadowUv[1],
          isRim
        )
          .then((est) => {
            commitState((s) => {
              const keyId = s.lighting.lights[0]?.id;
              if (!keyId) return s;
              return updateLightById(s, keyId, {
                azimuth_deg: est.azimuthDeg,
                elevation_deg: est.elevationDeg,
              });
            });
          })
          .catch(() => {});
      }
    },
    [commitState, pinHighlightUv, pinModeActive, pinShadowUv]
  );

  const handlePanRefPhoto = useCallback(
    (dxPx: number, dyPx: number, panelW: number, panelH: number) => {
      commitState((s) => {
        const signedDx = s.camera.flip_h ? -dxPx : dxPx;
        const nextX = clampVal(s.reference.pan_xy[0] + signedDx / Math.max(1, panelW), -2, 2);
        const nextY = clampVal(s.reference.pan_xy[1] + dyPx / Math.max(1, panelH), -2, 2);
        return {
          ...s,
          reference: { ...s.reference, pan_xy: [nextX, nextY] },
        };
      }, false);
    },
    [commitState]
  );

  const handleZoomRefPhoto = useCallback(
    (deltaY: number) => {
      const clamped = Math.max(-180, Math.min(180, deltaY));
      const factor = Math.pow(0.9985, clamped);
      commitState(
        (s) => ({
          ...s,
          reference: {
            ...s.reference,
            zoom: clampVal(s.reference.zoom * factor, 0.25, 4.0),
          },
        }),
        false
      );
    },
    [commitState]
  );

  const handleDropFiles = (files: FileList) => {
    const file = files.item(0);
    if (!file) return;
    const lower = file.name.toLowerCase();
    if (lower.endsWith(".hdr")) {
      handleImportHdriFile(file);
    } else if (/\.(glb|gltf|obj|fbx)$/.test(lower)) {
      handleImportMeshFile(file);
    } else if (lower.endsWith(".png")) {
      if (file.size === 0 || file.size > 32 * 1024 * 1024) {
        showToast("PNG file must be between 1 byte and 32 MiB");
        return;
      }
      void file
        .arrayBuffer()
        .then((buf) => parsePngStateBytes(new Uint8Array(buf)))
        .then((restored) => {
          if (restored) {
            commitState((s) =>
              normalizeLegacyState({
                ...restored,
                ui: {
                  ...restored.ui,
                  theme: s.ui.theme,
                  mode: s.ui.mode,
                },
              })
            );
            if (
              restored.lighting.active_preset_id === null &&
              restored.lighting.warm_key_cool_bounce_lock
            ) {
              commitState((s) => applyWarmKeyCoolBounce(s), false);
            }
            showToast(`Restored scene from PNG Preset Card (${file.name})`);
          } else {
            handleLoadRefPhotoFile(file, true);
          }
        })
        .catch(() => {
          handleLoadRefPhotoFile(file, true);
        });
    } else if (/\.(jpe?g|webp)$/.test(lower)) {
      handleLoadRefPhotoFile(file, true);
    } else if (lower.endsWith(".json")) {
      handleImportPresetsFile(file);
    } else {
      showToast(`Unsupported drop file: ${file.name}`);
    }
  };

  const handleSavePreset = (name: string) => {
    void savePresetAtomic(name, "custom", stateRef.current)
      .then(() => listPresets())
      .then((items) => {
        setPresets(items);
        showToast(`Saved preset "${name}"`);
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "Failed to save preset");
      });
  };

  const handleLoadPreset = (presetId: string) => {
    void loadPreset(presetId)
      .then((p) => {
        if (!p) return;
        commitState((s) =>
          normalizeLegacyState({
            ...s,
            asset: {
              ...s.asset,
              asset_id: p.asset_id,
              hand_pose: p.hand_pose ?? s.asset.hand_pose,
            },
            lighting: p.lighting,
            material: p.material,
            camera: p.camera ?? s.camera,
            value_study: p.value_study ?? s.value_study,
          })
        );
        showToast(`Loaded preset "${p.name}"`);
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "Failed to load preset");
      });
  };

  const handleDeletePreset = (presetId: string) => {
    void deletePreset(presetId)
      .then(() => listPresets())
      .then((items) => {
        setPresets(items);
        showToast("Deleted preset");
      })
      .catch(() => {});
  };

  const handleExportPresetsJson = () => {
    const json = exportPresetsBundleJson(presets);
    const blob = new Blob([json], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "heliodon_presets.json";
    a.click();
    URL.revokeObjectURL(url);
    showToast(`Exported ${presets.length} presets`);
  };

  const handleImportPresetsFile = (file: File) => {
    void file
      .text()
      .then(async (raw) => {
        const imported = parseImportedPresetsJson(raw);
        for (const p of imported) {
          const tempState: HeliodonState = normalizeLegacyState({
            ...stateRef.current,
            asset: {
              ...stateRef.current.asset,
              asset_id: p.asset_id,
              hand_pose: p.hand_pose ?? stateRef.current.asset.hand_pose,
            },
            lighting: p.lighting,
            material: p.material,
            camera: p.camera ?? stateRef.current.camera,
            value_study: p.value_study ?? stateRef.current.value_study,
          });
          await savePresetAtomic(p.name, p.category, tempState);
        }
        const refreshed = await listPresets();
        setPresets(refreshed);
        showToast(`Imported ${imported.length} preset(s)`);
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "Invalid preset JSON");
      });
  };

  const handleUpdateSettings = useCallback(
    (patch: Partial<AppSettings>) => {
      if (patch.theme !== undefined && patch.theme !== settingsRef.current.theme) {
        triggerThemeSwitchFreeze();
      }
      const next = { ...settingsRef.current, ...patch };
      settingsRef.current = next;
      setSettings(next);
      scheduleSaveSettings(next);

      if (patch.theme !== undefined || patch.gizmosAlwaysVisible !== undefined || patch.liveSyncEnabled !== undefined) {
        commitState(
          (s) => ({
            ...s,
            ui: {
              ...s.ui,
              theme: patch.theme ?? s.ui.theme,
              gizmos_auto_hide:
                patch.gizmosAlwaysVisible !== undefined
                  ? !patch.gizmosAlwaysVisible
                  : s.ui.gizmos_auto_hide,
            },
            sync_meta: {
              ...s.sync_meta,
              live_sync_enabled:
                patch.liveSyncEnabled !== undefined
                  ? patch.liveSyncEnabled
                  : s.sync_meta.live_sync_enabled,
            },
          }),
          false
        );
      }
      if (patch.qualityPreset !== undefined && next.qualityPreset !== "high_performance") {
        if (settleTimerRef.current !== null) {
          window.clearTimeout(settleTimerRef.current);
          settleTimerRef.current = null;
        }
        interactiveScaleRef.current = 1.0;
      }
      if ((patch.qualityPreset !== undefined || patch.lowMemoryMode !== undefined) && isTauriRuntime()) {
        const shadowMapSize = next.qualityPreset === "high_performance" ? 1024 : 2048;
        void setRenderQuality(!next.lowMemoryMode, shadowMapSize)
          .then(() => {
            dirtyRef.current = true;
            scheduleRender();
          })
          .catch(() => {});
      }
      if (patch.qualityPreset !== undefined || patch.renderResolutionCap !== undefined) {
        dirtyRef.current = true;
        scheduleRender();
      }
      if (patch.compactOpacity !== undefined) {
        setWindowOpacity(patch.compactOpacity);
        if (compactModeRef.current) {
          void setNativeWindowOpacity(patch.compactOpacity).catch(() => {});
        }
      }
    },
    [commitState, scheduleRender, scheduleSaveSettings]
  );

  const handleOrbitCamera = useCallback(
    (dxPx: number, dyPx: number) =>
      commitState(
        (s) => {
          const { deltaYawDeg, deltaPitchDeg } = computeCameraOrbitDeltaDeg(
            dxPx,
            dyPx,
            s.camera.flip_h,
            settingsRef.current.invertOrbitX
          );
          return {
            ...s,
            camera: {
              ...s.camera,
              yaw_deg: s.camera.yaw_deg + deltaYawDeg,
              pitch_deg: Math.max(-85, Math.min(85, s.camera.pitch_deg + deltaPitchDeg)),
            },
          };
        },
        false
      ),
    [commitState]
  );

  const handlePanCamera = useCallback(
    (dx: number, dy: number) =>
      commitState(
        (s) => ({
          ...s,
          camera: {
            ...s.camera,
            target: [
              Math.max(-2, Math.min(2, s.camera.target[0] + dx)),
              Math.max(-2, Math.min(2, s.camera.target[1] + dy)),
              s.camera.target[2],
            ],
          },
        }),
        false
      ),
    [commitState]
  );

  const handleDismissOnboarding = useCallback(() => {
    handleUpdateSettings({ onboardingDismissed: true });
  }, [handleUpdateSettings]);

  const handleWindowOpacityChange = useCallback(
    (op: number) => {
      setWindowOpacity(op);
      const next = { ...settingsRef.current, compactOpacity: op };
      settingsRef.current = next;
      setSettings(next);
      scheduleSaveSettings(next);
      void setNativeWindowOpacity(op).catch(() => {});
    },
    [scheduleSaveSettings]
  );

  const handleUpdateShortcut = (action: ShortcutAction, binding: string) => {
    const next: AppSettings = {
      ...settingsRef.current,
      shortcuts: {
        ...settingsRef.current.shortcuts,
        [action]: binding,
      },
    };
    setSettings(next);
    void saveAppSettings(next);
  };

  const handleResetShortcuts = () => {
    const next: AppSettings = {
      ...settingsRef.current,
      shortcuts: createDefaultShortcuts(),
    };
    setSettings(next);
    void saveAppSettings(next);
    showToast("Restored default keyboard shortcuts");
  };

  return (
    <StudioTooltipProvider>
    <div
      className={`studio-shell ${compactMode ? "is-compact-shell" : ""}`}
      data-theme={state.ui.theme}
      data-mode={state.ui.mode}
    >
      <ViewportCanvas
        canvasRef={canvasRef}
        state={state}
        selectedLightId={selectedLightId}
        userModels={userModels}
        toastMessage={toastMessage}
        compactMode={compactMode}
        compactLightOpen={compactLightOpen}
        pinnedOnTop={pinnedOnTop}
        windowOpacity={windowOpacity}
        eyedropperActive={eyedropperActive}
        pickedPixel={pickedPixel}
        hasRefPhoto={refPhotoName !== null}
        refPhotoName={refPhotoName}
        refLowConfidence={refLowConfidence}
        pinModeActive={pinModeActive}
        pinHighlightUv={pinHighlightUv}
        pinShadowUv={pinShadowUv}
        canUndo={undoCounts.undo > 0}
        canRedo={undoCounts.redo > 0}
        abActive={abActive}
        abHasSnapshot={abHasSnapshot}
        onboardingDismissed={Boolean(settings.onboardingDismissed)}
        shortcuts={settings.shortcuts}
        hoverInfo={hoverInfo}
        fingerDragVisual={fingerDragVisual}
        onViewportPointerEnter={handleViewportEnter}
        onViewportPointerLeave={handleViewportLeave}
        onViewportPointerMove={handleViewportPointerMove}
        onViewportPointerDown={handleViewportPointerDown}
        onViewportPointerUp={handleViewportPointerUp}
        onFingerDragMove={handleFingerDragMove}
        onTransformDragMove={handleTransformDragMove}
        onViewportClick={handleViewportClick}
        onSetTransformMode={handleSetTransformMode}
        onViewportWheel={handleViewportWheel}
        onOrbitCamera={handleOrbitCamera}
        onPanCamera={handlePanCamera}
        onSliderDragStart={handleSliderDragStart}
        onSliderDragEnd={handleSliderDragEnd}
        onSelectLight={setSelectedLightId}
        onUpdateLight={handleUpdateLight}
        onApplyClassic={handleApplyClassic}
        onToggleLightSolo={handleToggleLightSolo}
        onToggleLightMute={handleToggleLightMute}
        onClearSoloMute={handleClearSoloMute}
        onSetLightKind={handleSetLightKind}
        onPickPixelAt={(x, y, w, h) => handlePickPixelAt(x, y, w, h, false)}
        onCommitPickedPixel={(x, y, w, h) => handlePickPixelAt(x, y, w, h, true)}
        onCopyPickedHex={(hex) => {
          void navigator.clipboard?.writeText(hex).catch(() => {});
          showToast(`Copied ${hex}`);
        }}
        onClearPickedPixel={() => setPickedPixel(null)}
        onToggleEyedropper={() => setEyedropperActive((v) => !v)}
        onToggleGrayBackdrop={() =>
          commitState((s) => ({
            ...s,
            ui: { ...s.ui, calibrated_gray_backdrop: !s.ui.calibrated_gray_backdrop },
          }))
        }
        onToggleGrayFrame={() =>
          commitState((s) => ({
            ...s,
            ui: { ...s.ui, calibrated_gray_frame: !s.ui.calibrated_gray_frame },
          }))
        }
        onToggleTheme={() => {
          triggerThemeSwitchFreeze();
          const nextTheme: ThemeMode =
            state.ui.theme === "dark_studio" ? "editorial_light" : "dark_studio";
          commitState((s) => ({
            ...s,
            ui: { ...s.ui, theme: nextTheme },
          }));
          const nextSettings: AppSettings = { ...settingsRef.current, theme: nextTheme };
          setSettings(nextSettings);
          void saveAppSettings(nextSettings);
        }}
        onSetMode={(mode) => {
          if (mode === "simple") {
            setPinModeActive(false);
          }
          commitState((s) => ({ ...s, ui: { ...s.ui, mode } }));
        }}
        onSelectAsset={handleSelectAsset}
        onDeleteUserModel={handleDeleteUserModel}
        onImportMeshFile={handleImportMeshFile}
        onOpenSettings={() => setSettingsOpen(true)}
        onSetValueMode={(mode: ValueMode) =>
          commitState((s) => ({ ...s, value_study: { ...s.value_study, value_mode: mode } }))
        }
        onToggleSquint={() =>
          commitState((s) => ({
            ...s,
            value_study: { ...s.value_study, squint_enabled: !s.value_study.squint_enabled },
          }))
        }
        onToggleTerminator={() =>
          commitState((s) => ({
            ...s,
            value_study: {
              ...s.value_study,
              terminator_enabled: !s.value_study.terminator_enabled,
            },
          }))
        }
        onTogglePlanar={() =>
          commitState((s) => ({
            ...s,
            material: { ...s.material, planar_shading: !s.material.planar_shading },
          }))
        }
        onToggleFlipH={() =>
          commitState((s) => ({
            ...s,
            camera: { ...s.camera, flip_h: !s.camera.flip_h },
          }))
        }
        onToggleCameraLock={() =>
          commitState((s) => ({
            ...s,
            camera: { ...s.camera, locked: !s.camera.locked },
          }))
        }
        onToggleGizmosVisible={() =>
          commitState((s) => ({
            ...s,
            ui: { ...s.ui, gizmos_visible: !s.ui.gizmos_visible },
          }))
        }
        onToggleGizmosAlwaysVisible={() =>
          commitState((s) => ({
            ...s,
            ui: { ...s.ui, gizmos_auto_hide: !s.ui.gizmos_auto_hide },
          }))
        }
        onToggleCompactLight={() => setCompactLightOpen((v) => !v)}
        onCloseCompactLight={() => setCompactLightOpen(false)}
        onUndo={handleUndo}
        onRedo={handleRedo}
        onCameraSlotClick={handleCameraSlot}
        onApplyCameraAngle={handleApplyCameraAngle}
        onToggleAbCompare={handleToggleAbCompare}
        onCycleFocalLength={() =>
          commitState((s) => {
            const idx = FOCAL_CYCLE.indexOf(s.camera.focal_length_mm);
            const nextMm = FOCAL_CYCLE[(idx + 1) % FOCAL_CYCLE.length];
            return { ...s, camera: { ...s.camera, focal_length_mm: nextMm } };
          })
        }
        onSetProjection={(projection) =>
          commitState((s) => ({ ...s, camera: { ...s.camera, projection } }))
        }
        onResetCamera={handleResetCamera}
        onDismissOnboarding={handleDismissOnboarding}
        onTogglePin={handleTogglePin}
        onToggleCompact={handleToggleCompact}
        onWindowOpacityChange={handleWindowOpacityChange}
        onStartWindowDrag={() => {
          void startWindowDrag().catch(() => {});
        }}
        onStartWindowResizeSE={() => {
          void startWindowResizeSE().catch(() => {});
        }}
        onCopyPngClipboard={handleCopyPngClipboard}
        onExportPng={handleExportPng}
        onCopyContactSheet={handleCopyContactSheet}
        onExportContactSheet={handleExportContactSheet}
        onImportPngCardFile={handleImportPngCardFile}
        onDropFiles={handleDropFiles}
        onUpdateGuides={handleUpdateGuides}
        onUpdateReference={handleUpdateReference}
        onLoadRefPhotoFile={(f) => handleLoadRefPhotoFile(f, false)}
        onClearRefPhoto={handleClearRefPhoto}
        onResetRefPanZoom={handleResetRefPanZoom}
        onMatchLightAndNotan={handleMatchLightAndNotan}
        onTogglePinMode={handleTogglePinMode}
        onPlaceRefPin={handlePlaceRefPin}
        onToggleRefRim={handleToggleRefRim}
        onPanRefPhoto={handlePanRefPhoto}
        onZoomRefPhoto={handleZoomRefPhoto}
      />

      {!compactMode && (
        <InspectorPanel
          activeTab={activeTab}
          state={state}
          selectedLightId={selectedLightId}
          presets={presets}
          userModels={userModels}
          importingMesh={importingMesh}
          lastMeshReport={lastMeshReport}
          customHdriName={customHdriName}
          selectedHandPart={selectedHandPart}
          handRigSubTab={handRigSubTab}
          customHandPoses={customHandPoses}
          onTabChange={setActiveTab}
          onHandRigSubTabChange={setHandRigSubTab}
          onSelectHandPart={setSelectedHandPart}
          onSetHandParam={handleSetHandParam}
          onApplyHandPreset={handleApplyHandPreset}
          onResetHandPose={handleResetHandPose}
          onHandGestureStart={beginPoseGesture}
          onHandGestureEnd={endPoseGesture}
          onSelectHoldingProp={handleSelectHoldingProp}
          onSaveCustomHandPose={handleSaveCustomHandPose}
          onApplyCustomHandPose={handleApplyCustomHandPose}
          onDeleteCustomHandPose={handleDeleteCustomHandPose}
          onSelectSlot={handleSelectSlot}
          onClearSlot={handleClearSlot}
          onUpdateSlotTransform={handleUpdateSlotTransform}
          onResetSlotTransform={handleResetSlotTransform}
          onSetSlotSocket={handleSetSlotSocket}
          onToggleAtelierBridge={handleToggleAtelierBridge}
          onSelectLight={setSelectedLightId}
          onApplyClassic={handleApplyClassic}
          onUpdateLight={handleUpdateLight}
          onToggleLightSolo={handleToggleLightSolo}
          onRemoveLight={handleRemoveLight}
          onSliderDragStart={handleSliderDragStart}
          onSliderDragEnd={handleSliderDragEnd}
          onSelectMaterial={handleSelectMaterial}
          onUpdateState={commitState}
          onSelectAsset={handleSelectAsset}
          onDeleteUserModel={handleDeleteUserModel}
          onImportMeshFile={handleImportMeshFile}
          onImportHdriFile={handleImportHdriFile}
          onSavePreset={handleSavePreset}
          onLoadPreset={handleLoadPreset}
          onDeletePreset={handleDeletePreset}
          onExportPresetsJson={handleExportPresetsJson}
          onImportPresetsFile={handleImportPresetsFile}
          onCopyPngClipboard={handleCopyPngClipboard}
          onExportPng={handleExportPng}
          onCopyContactSheet={handleCopyContactSheet}
          onExportContactSheet={handleExportContactSheet}
          onImportPngCardFile={handleImportPngCardFile}
          onUploadGoboPng={handleUploadGoboPng}
          onClearGoboPng={handleClearGoboPng}
          onUploadMatcapPng={handleUploadMatcapPng}
          onClearMatcapPng={handleClearMatcapPng}
          onToggleWarmKeyCoolBounce={handleToggleWarmKeyCoolBounce}
          onSaveCameraSlot={(slotIdx) => handleCameraSlot(slotIdx, true)}
          onRecallCameraSlot={(slotIdx) => handleCameraSlot(slotIdx, false)}
        />
      )}

      <SettingsModal
        open={settingsOpen}
        settings={settings}
        userModels={userModels}
        activeAssetId={state.asset.asset_id}
        onClose={() => setSettingsOpen(false)}
        onUpdateSettings={handleUpdateSettings}
        onUpdateShortcut={handleUpdateShortcut}
        onResetShortcuts={handleResetShortcuts}
        onLoadAsset={(id) => {
          handleSelectAsset(id);
          setSettingsOpen(false);
        }}
        onDeleteUserModel={handleDeleteUserModel}
        onResetAllScene={handleResetAllScene}
      />
    </div>
    </StudioTooltipProvider>
  );
};

export default App;
