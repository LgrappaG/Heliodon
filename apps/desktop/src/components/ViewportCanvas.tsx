import React, { useEffect, useRef, useState } from "react";
import {
  hexToLinearRgb,
  kelvinToSrgbHex,
  linearRgbToHex,
} from "../lib/colorUtils";
import { middleTruncate } from "../lib/uiHelpers";
import type { ShortcutAction } from "../lib/settings";
import type {
  GizmoHoverInfo,
  HandFingerIndex,
  HeliodonState,
  LightEntry,
  LightKind,
  PickedPixel,
  ProjectionMode,
  UiMode,
  UserModelInfo,
  ValueMode,
} from "../types/heliodon";
import { ColorSwatchInput } from "./ColorSwatchInput";
import {
  IconBrand,
  IconChevronDown,
  IconCircle,
  IconClose,
  IconCompact,
  IconCopy,
  IconDownload,
  IconExpand,
  IconEyedropper,
  IconFlipH,
  IconFrame,
  IconGizmo,
  IconLens,
  IconLight,
  IconLock,
  IconMoon,
  IconNotan,
  IconPin,
  IconRedo,
  IconReset,
  IconSettings,
  IconSquint,
  IconSun,
  IconTerminator,
  IconTrash,
  IconUndo,
  IconUnlock,
  IconUpload,
} from "./Icons";
import {
  BUILTIN_HAND_MODELS,
  BUILTIN_HEAD_MODELS,
  CLASSIC_PRESETS,
  PRIMITIVE_MODELS,
} from "./InspectorPanel";
import { ScrubSlider } from "./ScrubSlider";
import { StudioTooltip } from "./StudioTooltip";

interface ContextMenuState {
  lightIdx: number;
  x: number;
  y: number;
}

function describeArcPath(cx: number, cy: number, r: number, startDeg: number, endDeg: number): string {
  const s = (startDeg * Math.PI) / 180;
  const e = (endDeg * Math.PI) / 180;
  const x1 = cx + r * Math.cos(s);
  const y1 = cy + r * Math.sin(s);
  const x2 = cx + r * Math.cos(e);
  const y2 = cy + r * Math.sin(e);
  const large = Math.abs(endDeg - startDeg) > 180 ? 1 : 0;
  return `M ${x1.toFixed(2)} ${y1.toFixed(2)} A ${r} ${r} 0 ${large} 1 ${x2.toFixed(2)} ${y2.toFixed(2)}`;
}

export interface FingerDragVisual {
  finger: HandFingerIndex;
  anchorX: number;
  anchorY: number;
  mode: "curl" | "splay" | "opposition" | "ik";
  readout: string;
  progress01: number;
  targetX?: number;
  targetY?: number;
  snapped?: boolean;
}

export type CameraAnglePreset = "front" | "three_quarter" | "left" | "right" | "top" | "low";

export type ViewportPointerDownResult = {
  mode: "gizmo" | "finger" | "camera" | "pan" | "zoom" | "locked";
  lightIdx?: number;
};

interface ViewportCanvasProps {
  canvasRef: React.RefObject<HTMLCanvasElement | null>;
  state: HeliodonState;
  selectedLightId: string;
  userModels: UserModelInfo[];
  toastMessage: string | null;
  compactMode: boolean;
  compactLightOpen: boolean;
  pinnedOnTop: boolean;
  windowOpacity: number;
  eyedropperActive: boolean;
  pickedPixel: PickedPixel | null;
  canUndo: boolean;
  canRedo: boolean;
  abActive: boolean;
  abHasSnapshot: boolean;
  onboardingDismissed: boolean;
  shortcuts: Partial<Record<ShortcutAction, string>>;
  hoverInfo: GizmoHoverInfo | null;
  fingerDragVisual: FingerDragVisual | null;
  onViewportPointerEnter: () => void;
  onViewportPointerLeave: () => void;
  onViewportPointerMove: (
    xLogical: number,
    yLogical: number,
    viewW: number,
    viewH: number,
    shiftHeld: boolean,
    altHeld: boolean,
    ctrlHeld: boolean
  ) => void;
  onViewportPointerDown: (
    xLogical: number,
    yLogical: number,
    viewW: number,
    viewH: number,
    button: number,
    shiftHeld: boolean,
    altHeld: boolean,
    ctrlHeld: boolean,
    spaceHeld: boolean
  ) => ViewportPointerDownResult;
  onViewportPointerUp: () => void;
  onFingerDragMove: (
    dxPx: number,
    dyPx: number,
    xLogical: number,
    yLogical: number,
    viewW: number,
    viewH: number,
    shiftHeld: boolean
  ) => void;
  onViewportWheel: (
    deltaY: number,
    xLogical: number,
    yLogical: number,
    viewW: number,
    viewH: number
  ) => void;
  onOrbitCamera: (dx: number, dy: number) => void;
  onPanCamera: (dx: number, dy: number) => void;
  onSliderDragStart: () => void;
  onSliderDragEnd: () => void;
  onSelectLight: (lightId: string) => void;
  onUpdateLight: (lightId: string, patch: Partial<LightEntry>) => void;
  onApplyClassic: (presetId: string) => void;
  onToggleLightSolo: (lightIdx: number) => void;
  onToggleLightMute: (lightIdx: number) => void;
  onClearSoloMute: () => void;
  onSetLightKind: (lightIdx: number, kind: LightKind) => void;
  onPickPixelAt: (xLogical: number, yLogical: number, viewW: number, viewH: number) => void;
  onCommitPickedPixel: (xLogical: number, yLogical: number, viewW: number, viewH: number) => void;
  onCopyPickedHex: (hex: string) => void;
  onClearPickedPixel: () => void;
  onToggleEyedropper: () => void;
  onToggleGrayBackdrop: () => void;
  onToggleGrayFrame: () => void;
  onToggleTheme: () => void;
  onSetMode: (mode: UiMode) => void;
  onSelectAsset: (assetId: string) => void;
  onDeleteUserModel: (assetId: string) => void;
  onImportMeshFile: (file: File) => void;
  onOpenSettings: () => void;
  onSetValueMode: (mode: ValueMode) => void;
  onToggleSquint: () => void;
  onToggleTerminator: () => void;
  onTogglePlanar: () => void;
  onToggleFlipH: () => void;
  onToggleCameraLock: () => void;
  onToggleGizmosVisible: () => void;
  onToggleGizmosAlwaysVisible: () => void;
  onToggleCompactLight: () => void;
  onCloseCompactLight: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onCameraSlotClick: (slotIdx: number, save: boolean) => void;
  onApplyCameraAngle: (angle: CameraAnglePreset) => void;
  onToggleAbCompare: (storeOnly: boolean) => void;
  onCycleFocalLength: () => void;
  onSetProjection: (proj: ProjectionMode) => void;
  onResetCamera: () => void;
  onDismissOnboarding: () => void;
  onTogglePin: () => void;
  onToggleCompact: () => void;
  onWindowOpacityChange: (opacity: number) => void;
  onStartWindowDrag: () => void;
  onStartWindowResizeSE: () => void;
  onCopyPngClipboard: () => void;
  onExportPng: () => void;
  onCopyContactSheet: () => void;
  onExportContactSheet: () => void;
  onImportPngCardFile: (file: File) => void;
  onDropFiles: (files: FileList) => void;
}

const VALUE_MODES_ADV: ReadonlyArray<{ id: ValueMode; label: string }> = [
  { id: "off", label: "Off" },
  { id: "rec709", label: "Rec709" },
  { id: "oklab", label: "OKLab" },
  { id: "notan_2t", label: "2T" },
  { id: "notan_3t", label: "3T" },
  { id: "notan_5t", label: "5T" },
  { id: "silhouette", label: "Silh" },
];

const MATERIAL_LABELS: Readonly<Record<string, string>> = {
  matte_clay: "Matte Clay",
  skin_sss: "Skin SSS",
  metallic: "Metallic",
  fresnel: "Fresnel",
  toon: "Toon",
  hair: "Hair",
  cloth: "Cloth",
  ceramic: "Ceramic",
  matcap: "MatCap",
  custom: "Custom",
};

const KIND_LABELS: Readonly<Record<number, string>> = {
  0: "Key",
  1: "Fill",
  2: "Rim",
  3: "Area",
  4: "Point",
};

type DragMode = "camera" | "pan" | "zoom" | "gizmo" | "finger" | null;

const CAMERA_ANGLE_PRESETS: ReadonlyArray<{ id: CameraAnglePreset; label: string }> = [
  { id: "front", label: "Front" },
  { id: "three_quarter", label: "3/4" },
  { id: "left", label: "Left" },
  { id: "right", label: "Right" },
  { id: "top", label: "Top" },
  { id: "low", label: "Low" },
];

function resolveAssetDisplayName(assetId: string, userModels: UserModelInfo[]): string {
  const head = BUILTIN_HEAD_MODELS.find((m) => m.id === assetId);
  if (head) return head.label;
  const hand = BUILTIN_HAND_MODELS.find((m) => m.id === assetId);
  if (hand) return hand.label;
  const prim = PRIMITIVE_MODELS.find((m) => m.id === assetId);
  if (prim) return prim.label;
  const user = userModels.find((m) => m.assetId === assetId);
  if (user) return user.filename;
  return assetId;
}

function compactLightName(light: LightEntry, idx: number): string {
  if (idx === 0 || light.kind === "key") return "Key";
  if (light.kind === "fill") return "Fill";
  if (light.kind === "rim") return "Rim";
  return `L${idx + 1}`;
}

const ViewportCanvasInner: React.FC<ViewportCanvasProps> = ({
  canvasRef,
  state,
  selectedLightId,
  userModels,
  toastMessage,
  compactMode,
  compactLightOpen,
  pinnedOnTop,
  windowOpacity,
  eyedropperActive,
  pickedPixel,
  canUndo,
  canRedo,
  abActive,
  abHasSnapshot,
  onboardingDismissed,
  shortcuts,
  hoverInfo,
  fingerDragVisual,
  onViewportPointerEnter,
  onViewportPointerLeave,
  onViewportPointerMove,
  onViewportPointerDown,
  onViewportPointerUp,
  onFingerDragMove,
  onViewportWheel,
  onOrbitCamera,
  onPanCamera,
  onSliderDragStart,
  onSliderDragEnd,
  onSelectLight,
  onUpdateLight,
  onApplyClassic,
  onToggleLightSolo,
  onToggleLightMute,
  onClearSoloMute,
  onSetLightKind,
  onPickPixelAt,
  onCommitPickedPixel,
  onCopyPickedHex,
  onClearPickedPixel,
  onToggleEyedropper,
  onToggleGrayBackdrop,
  onToggleGrayFrame,
  onToggleTheme,
  onSetMode,
  onSelectAsset,
  onDeleteUserModel,
  onImportMeshFile,
  onOpenSettings,
  onSetValueMode,
  onToggleSquint,
  onToggleTerminator,
  onTogglePlanar,
  onToggleFlipH,
  onToggleCameraLock,
  onToggleGizmosVisible,
  onToggleGizmosAlwaysVisible,
  onToggleCompactLight,
  onCloseCompactLight,
  onUndo,
  onRedo,
  onCameraSlotClick,
  onApplyCameraAngle,
  onToggleAbCompare,
  onCycleFocalLength,
  onSetProjection,
  onResetCamera,
  onDismissOnboarding,
  onTogglePin,
  onToggleCompact,
  onWindowOpacityChange,
  onStartWindowDrag,
  onStartWindowResizeSE,
  onCopyPngClipboard,
  onExportPng,
  onCopyContactSheet,
  onExportContactSheet,
  onImportPngCardFile,
  onDropFiles,
}) => {
  const stageRef = useRef<HTMLElement | null>(null);
  const modelPickerRef = useRef<HTMLDivElement | null>(null);
  const anglePickerRef = useRef<HTMLDivElement | null>(null);
  const exportMenuRef = useRef<HTMLDivElement | null>(null);
  const compactDrawerRef = useRef<HTMLDivElement | null>(null);
  const studyPopoverRef = useRef<HTMLDivElement | null>(null);
  const topMeshInputRef = useRef<HTMLInputElement | null>(null);
  const topPngCardInputRef = useRef<HTMLInputElement | null>(null);
  const dragModeRef = useRef<DragMode>(null);
  const spaceHeldRef = useRef(false);
  const lastPosRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 });
  const canvasRectRef = useRef<{ left: number; top: number; width: number; height: number } | null>(
    null
  );

  const [stageHover, setStageHover] = useState(false);
  const [spaceGrabbing, setSpaceGrabbing] = useState(false);
  const [ctxMenu, setCtxMenu] = useState<ContextMenuState | null>(null);
  const [modelMenuOpen, setModelMenuOpen] = useState(false);
  const [modelSearch, setModelSearch] = useState("");
  const [angleMenuOpen, setAngleMenuOpen] = useState(false);
  const [exportMenuOpen, setExportMenuOpen] = useState(false);
  const [confirmDeleteModelId, setConfirmDeleteModelId] = useState<string | null>(null);
  const [compactStudyOpen, setCompactStudyOpen] = useState(false);

  const isSimple = state.ui.mode === "simple";
  const isMatcap = state.material.preset === "matcap";
  const grayActive =
    state.ui.calibrated_gray_backdrop || state.ui.theme === "editorial_light";
  const assetLabel = middleTruncate(resolveAssetDisplayName(state.asset.asset_id, userModels), 22);
  const matLabel = MATERIAL_LABELS[state.material.preset] ?? state.material.preset;

  const activeCompactLight =
    state.lighting.lights.find((l) => l.id === selectedLightId) ?? state.lighting.lights[0];
  const compactColorMode = activeCompactLight.color_mode ?? "kelvin";
  const compactSwatchHex =
    compactColorMode === "rgb"
      ? linearRgbToHex(activeCompactLight.tint_rgb)
      : kelvinToSrgbHex(activeCompactLight.kelvin);

  const soloedLight = state.lighting.lights.find((l) => l.solo);
  const allMuted =
    state.lighting.lights.length > 0 && state.lighting.lights.every((l) => l.muted);

  useEffect(() => {
    const updateRect = () => {
      const el = canvasRef.current ?? stageRef.current;
      if (!el) return;
      const r = el.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        canvasRectRef.current = { left: r.left, top: r.top, width: r.width, height: r.height };
      }
    };
    updateRect();
    const target = canvasRef.current ?? stageRef.current;
    const ro =
      target && typeof ResizeObserver !== "undefined" ? new ResizeObserver(updateRect) : null;
    if (ro && target) ro.observe(target);
    window.addEventListener("resize", updateRect);
    window.addEventListener("scroll", updateRect, true);
    return () => {
      ro?.disconnect();
      window.removeEventListener("resize", updateRect);
      window.removeEventListener("scroll", updateRect, true);
    };
  }, [canvasRef, compactMode, isSimple]);

  useEffect(() => {
    const isTypingTarget = (target: EventTarget | null) => {
      const el = target as HTMLElement | null;
      return Boolean(el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable));
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.code === "Space" && !e.repeat && !isTypingTarget(e.target)) {
        spaceHeldRef.current = true;
        setSpaceGrabbing(true);
      }
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code === "Space") {
        spaceHeldRef.current = false;
        setSpaceGrabbing(false);
      }
    };
    const onBlur = () => {
      spaceHeldRef.current = false;
      setSpaceGrabbing(false);
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", onBlur);
    };
  }, []);

  const totalModelsCount =
    BUILTIN_HEAD_MODELS.length +
    BUILTIN_HAND_MODELS.length +
    PRIMITIVE_MODELS.length +
    userModels.length;
  const searchNeedle = modelSearch.trim().toLowerCase();
  const filterModel = (label: string) =>
    !searchNeedle || label.toLowerCase().includes(searchNeedle);

  useEffect(() => {
    if (!modelMenuOpen && !angleMenuOpen && !exportMenuOpen && !compactLightOpen && !compactStudyOpen)
      return;
    const onPointerDownOutside = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (modelMenuOpen && modelPickerRef.current && !modelPickerRef.current.contains(target)) {
        setModelMenuOpen(false);
        setConfirmDeleteModelId(null);
      }
      if (angleMenuOpen && anglePickerRef.current && !anglePickerRef.current.contains(target)) {
        setAngleMenuOpen(false);
      }
      if (exportMenuOpen && exportMenuRef.current && !exportMenuRef.current.contains(target)) {
        setExportMenuOpen(false);
      }
      if (
        compactLightOpen &&
        compactDrawerRef.current &&
        !compactDrawerRef.current.contains(target) &&
        !(target as HTMLElement).closest?.("[data-compact-light-trigger]")
      ) {
        onCloseCompactLight();
      }
      if (
        compactStudyOpen &&
        studyPopoverRef.current &&
        !studyPopoverRef.current.contains(target) &&
        !(target as HTMLElement).closest?.("[data-compact-study-trigger]")
      ) {
        setCompactStudyOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (modelMenuOpen) {
        setModelMenuOpen(false);
        setConfirmDeleteModelId(null);
      }
      if (angleMenuOpen) setAngleMenuOpen(false);
      if (exportMenuOpen) setExportMenuOpen(false);
      if (compactStudyOpen) setCompactStudyOpen(false);
      if (compactLightOpen) onCloseCompactLight();
    };
    window.addEventListener("pointerdown", onPointerDownOutside, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("pointerdown", onPointerDownOutside, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [modelMenuOpen, angleMenuOpen, exportMenuOpen, compactLightOpen, compactStudyOpen, onCloseCompactLight]);

  useEffect(() => {
    if (!compactMode) {
      setCompactStudyOpen(false);
    }
  }, [compactMode]);

  const getLocalCoords = (
    e:
      | React.PointerEvent<HTMLElement>
      | React.MouseEvent<HTMLElement>
      | React.WheelEvent<HTMLElement>
  ) => {
    let rect = canvasRectRef.current;
    if (!rect) {
      const el = canvasRef.current ?? stageRef.current;
      const domRect = el?.getBoundingClientRect();
      if (domRect && domRect.width > 0 && domRect.height > 0) {
        rect = {
          left: domRect.left,
          top: domRect.top,
          width: domRect.width,
          height: domRect.height,
        };
        canvasRectRef.current = rect;
      }
    }
    if (!rect || rect.width <= 0 || rect.height <= 0) {
      return { x: 0, y: 0, w: 640, h: 480 };
    }
    return {
      x: e.clientX - rect.left,
      y: e.clientY - rect.top,
      w: rect.width,
      h: rect.height,
    };
  };

  const handleCanvasPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    setCtxMenu(null);
    if (!onboardingDismissed) {
      onDismissOnboarding();
    }
    setModelMenuOpen(false);
    setAngleMenuOpen(false);
    setExportMenuOpen(false);
    const { x, y, w, h } = getLocalCoords(e);

    if (eyedropperActive && e.button === 0) {
      onCommitPickedPixel(x, y, w, h);
      return;
    }

    if (e.button === 2) {
      const res = onViewportPointerDown(
        x,
        y,
        w,
        h,
        2,
        e.shiftKey,
        e.altKey,
        e.ctrlKey,
        spaceHeldRef.current
      );
      if (res.mode === "gizmo" && res.lightIdx !== undefined && res.lightIdx >= 0) {
        setCtxMenu({
          lightIdx: res.lightIdx,
          x: Math.max(8, Math.min(w - 156, x)),
          y: Math.max(8, Math.min(h - 210, y)),
        });
      }
      return;
    }

    e.currentTarget.setPointerCapture(e.pointerId);
    lastPosRef.current = { x: e.clientX, y: e.clientY };

    const res = onViewportPointerDown(
      x,
      y,
      w,
      h,
      e.button,
      e.shiftKey,
      e.altKey,
      e.ctrlKey,
      spaceHeldRef.current
    );
    dragModeRef.current = res.mode === "locked" ? null : res.mode;
  };

  const handleCanvasPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const { x, y, w, h } = getLocalCoords(e);
    if (eyedropperActive && e.buttons === 0) {
      onPickPixelAt(x, y, w, h);
      return;
    }
    const mode = dragModeRef.current;
    if (mode === "finger") {
      const dx = e.clientX - lastPosRef.current.x;
      const dy = e.clientY - lastPosRef.current.y;
      lastPosRef.current = { x: e.clientX, y: e.clientY };
      onFingerDragMove(dx, dy, x, y, w, h, e.shiftKey);
      return;
    }
    if (mode === "camera") {
      const dx = e.clientX - lastPosRef.current.x;
      const dy = e.clientY - lastPosRef.current.y;
      lastPosRef.current = { x: e.clientX, y: e.clientY };
      onOrbitCamera(dx, dy);
      return;
    }
    if (mode === "pan") {
      const dx = e.clientX - lastPosRef.current.x;
      const dy = e.clientY - lastPosRef.current.y;
      lastPosRef.current = { x: e.clientX, y: e.clientY };
      onPanCamera(-dx * 0.004, dy * 0.004);
      return;
    }
    if (mode === "zoom") {
      const dy = e.clientY - lastPosRef.current.y;
      lastPosRef.current = { x: e.clientX, y: e.clientY };
      if (dy !== 0) {
        onViewportWheel(dy * 2.2, x, y, w, h);
      }
      return;
    }
    lastPosRef.current = { x: e.clientX, y: e.clientY };
    onViewportPointerMove(x, y, w, h, e.shiftKey, e.altKey, e.ctrlKey);
  };

  const handleCanvasPointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (dragModeRef.current !== null) {
      onViewportPointerUp();
    }
    dragModeRef.current = null;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
  };

  const ctxLight: LightEntry | undefined =
    ctxMenu !== null ? state.lighting.lights[ctxMenu.lightIdx] : undefined;

  const showHoverTooltip =
    hoverInfo !== null &&
    hoverInfo.visible &&
    hoverInfo.hoveredLightIdx >= 0 &&
    hoverInfo.draggingLightIdx < 0 &&
    !eyedropperActive;

  const showDragIntensityBadge =
    hoverInfo !== null && hoverInfo.visible && hoverInfo.draggingLightIdx >= 0;

  return (
    <main
      ref={stageRef}
      className={`viewport-stage ${
        state.ui.calibrated_gray_frame ? "has-neutral-frame" : ""
      } ${compactMode ? "is-compact" : ""} ${eyedropperActive ? "is-eyedropper" : ""} ${
        state.camera.locked ? "is-locked" : ""
      } ${spaceGrabbing ? "is-panning" : ""}`}
      style={{
        backgroundColor: grayActive
          ? "var(--viewport-calibrated-gray)"
          : "var(--viewport-bg)",
      }}
      onPointerEnter={() => {
        setStageHover(true);
        onViewportPointerEnter();
      }}
      onPointerLeave={() => {
        setStageHover(false);
        onViewportPointerLeave();
      }}
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        if (e.dataTransfer.files.length > 0) {
          onDropFiles(e.dataTransfer.files);
        }
      }}
    >
      <input
        ref={topMeshInputRef}
        type="file"
        accept=".glb,.gltf,.obj,.fbx"
        className="sr-only"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) onImportMeshFile(f);
          e.target.value = "";
        }}
      />
      <input
        ref={topPngCardInputRef}
        type="file"
        accept=".png"
        className="sr-only"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) onImportPngCardFile(f);
          e.target.value = "";
        }}
      />

      {compactMode ? (
        /* Compact Frameless Top Drag Strip (single-click drag only; double-click never maximizes) */
        <div
          className={`compact-title-strip ${
            stageHover || compactLightOpen || compactStudyOpen || modelMenuOpen || ctxMenu !== null
              ? "is-visible"
              : ""
          }`}
          onPointerDown={(e) => {
            if (e.button !== 0 || e.detail > 1) {
              return;
            }
            if ((e.target as HTMLElement).closest("button, input, [role='slider']")) {
              return;
            }
            onStartWindowDrag();
          }}
          onDoubleClick={(e) => {
            e.preventDefault();
            e.stopPropagation();
          }}
        >
          <div className="compact-brand-cluster" ref={modelPickerRef}>
            <IconBrand size={15} />
            <button
              type="button"
              className="compact-model-btn"
              title="Switch Model or Import Mesh"
              aria-expanded={modelMenuOpen}
              onClick={() => setModelMenuOpen((v) => !v)}
            >
              <span className="compact-model-label">{assetLabel}</span>
              <IconChevronDown size={11} />
            </button>
            {modelMenuOpen && (
              <div
                className="model-popover compact-model-popover"
                role="listbox"
                aria-label="Study Model Selector"
                onPointerDown={(e) => e.stopPropagation()}
              >
                <div className="popover-heading">Study Heads &amp; Busts</div>
                {BUILTIN_HEAD_MODELS.map((m) => (
                  <button
                    key={m.id}
                    type="button"
                    role="option"
                    aria-selected={state.asset.asset_id === m.id}
                    className={`popover-item ${state.asset.asset_id === m.id ? "is-active" : ""}`}
                    onClick={() => {
                      onSelectAsset(m.id);
                      setModelMenuOpen(false);
                    }}
                  >
                    {m.label}
                  </button>
                ))}
                <div className="popover-divider" />
                <div className="popover-heading">Hands &amp; Anatomy</div>
                {BUILTIN_HAND_MODELS.map((m) => (
                  <button
                    key={m.id}
                    type="button"
                    role="option"
                    aria-selected={state.asset.asset_id === m.id}
                    className={`popover-item ${state.asset.asset_id === m.id ? "is-active" : ""}`}
                    onClick={() => {
                      onSelectAsset(m.id);
                      setModelMenuOpen(false);
                    }}
                  >
                    {m.label}
                  </button>
                ))}
                <div className="popover-divider" />
                <div className="popover-heading">Geometric Primitives</div>
                <div className="popover-grid">
                  {PRIMITIVE_MODELS.map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      role="option"
                      aria-selected={state.asset.asset_id === m.id}
                      className={`popover-item ${state.asset.asset_id === m.id ? "is-active" : ""}`}
                      onClick={() => {
                        onSelectAsset(m.id);
                        setModelMenuOpen(false);
                      }}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
                <div className="popover-divider" />
                <button
                  type="button"
                  className="popover-item popover-import-btn"
                  onClick={() => {
                    setModelMenuOpen(false);
                    topMeshInputRef.current?.click();
                  }}
                >
                  <IconUpload size={13} />
                  <span>Import Mesh (.fbx / .glb / .obj)</span>
                </button>
              </div>
            )}
          </div>
          <div className="compact-strip-actions">
            <button
              type="button"
              className="topbar-icon-btn"
              disabled={!canUndo}
              title={`Undo (${shortcuts.undo ?? "Ctrl+Z"})`}
              aria-label="Undo"
              onClick={onUndo}
            >
              <IconUndo size={12} />
            </button>
            <button
              type="button"
              className="topbar-icon-btn"
              title={`Reset Camera (${shortcuts.resetCamera ?? "R"})`}
              aria-label="Reset Camera"
              onClick={onResetCamera}
            >
              <IconReset size={12} />
            </button>
            <div className="compact-opacity-wrap">
              <ScrubSlider
                label="Opacity"
                value={Math.round(windowOpacity * 100)}
                min={25}
                max={100}
                step={1}
                defaultValue={85}
                unit="%"
                compact
                onChange={(pct) => onWindowOpacityChange(pct / 100)}
              />
            </div>
            <button
              type="button"
              className={`topbar-icon-btn ${pinnedOnTop ? "is-pinned" : ""}`}
              title={`Pin Always on Top (${shortcuts.togglePin ?? "Ctrl+Shift+P"})`}
              aria-pressed={pinnedOnTop}
              onClick={onTogglePin}
            >
              <IconPin size={13} />
            </button>
            <button
              type="button"
              className="topbar-icon-btn"
              title={`Expand to Full Studio (${shortcuts.toggleCompact ?? "Ctrl+Shift+M"})`}
              aria-label="Expand to Full Studio"
              onClick={onToggleCompact}
            >
              <IconExpand size={13} />
            </button>
          </div>
        </div>
      ) : (
        /* Full Studio Top Bar (Zero filler telemetry badges) */
        <div className="viewport-topbar">
          <div className="topbar-group">
            <div className="brand-lockup">
              <IconBrand size={20} />
              <span className="brand-wordmark">Heliodon</span>
            </div>

            <div className="model-switcher" ref={modelPickerRef}>
              <button
                type="button"
                className="model-switcher-btn"
                aria-expanded={modelMenuOpen}
                aria-haspopup="listbox"
                title="Switch 3D Study Form or Import Mesh"
                onClick={() => setModelMenuOpen((v) => !v)}
              >
                <span className="model-switcher-name">{assetLabel}</span>
                <span className="model-switcher-sep" aria-hidden="true">
                  /
                </span>
                <span className="model-switcher-mat">{matLabel}</span>
                <IconChevronDown size={13} />
              </button>

              {modelMenuOpen && (
                <div
                  className="model-popover"
                  role="listbox"
                  aria-label="Study Model Selector"
                  onPointerDown={(e) => e.stopPropagation()}
                >
                  {totalModelsCount >= 10 && (
                    <input
                      type="search"
                      className="list-search-input"
                      placeholder="Filter models…"
                      aria-label="Filter models"
                      value={modelSearch}
                      onChange={(e) => setModelSearch(e.target.value)}
                    />
                  )}
                  <div className="popover-heading">Study Heads &amp; Busts</div>
                  {BUILTIN_HEAD_MODELS.filter((m) => filterModel(m.label)).map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      role="option"
                      aria-selected={state.asset.asset_id === m.id}
                      className={`popover-item ${state.asset.asset_id === m.id ? "is-active" : ""}`}
                      onClick={() => {
                        onSelectAsset(m.id);
                        setModelMenuOpen(false);
                      }}
                    >
                      {m.label}
                    </button>
                  ))}

                  <div className="popover-divider" />
                  <div className="popover-heading">Hands &amp; Anatomy</div>
                  {BUILTIN_HAND_MODELS.filter((m) => filterModel(m.label)).map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      role="option"
                      aria-selected={state.asset.asset_id === m.id}
                      className={`popover-item ${state.asset.asset_id === m.id ? "is-active" : ""}`}
                      onClick={() => {
                        onSelectAsset(m.id);
                        setModelMenuOpen(false);
                      }}
                    >
                      {m.label}
                    </button>
                  ))}

                  <div className="popover-divider" />
                  <div className="popover-heading">Geometric Primitives</div>
                  <div className="popover-grid">
                    {PRIMITIVE_MODELS.filter((m) => filterModel(m.label)).map((m) => (
                      <button
                        key={m.id}
                        type="button"
                        role="option"
                        aria-selected={state.asset.asset_id === m.id}
                        className={`popover-item ${state.asset.asset_id === m.id ? "is-active" : ""}`}
                        onClick={() => {
                          onSelectAsset(m.id);
                          setModelMenuOpen(false);
                        }}
                      >
                        {m.label}
                      </button>
                    ))}
                  </div>

                  {userModels.length > 0 && (
                    <>
                      <div className="popover-divider" />
                      <div className="popover-heading">Imported Models</div>
                      {userModels
                        .filter((m) => filterModel(m.filename))
                        .map((m) => (
                          <div key={m.assetId} className="popover-item-row">
                            <button
                              type="button"
                              role="option"
                              aria-selected={state.asset.asset_id === m.assetId}
                              className={`popover-item ${
                                state.asset.asset_id === m.assetId ? "is-active" : ""
                              }`}
                              title={m.filename}
                              onClick={() => {
                                onSelectAsset(m.assetId);
                                setModelMenuOpen(false);
                              }}
                            >
                              <span className="middle-truncate-label">
                                {middleTruncate(m.filename, 24)}
                              </span>
                            </button>
                          {confirmDeleteModelId === m.assetId ? (
                            <div className="row gap-xs" onClick={(e) => e.stopPropagation()}>
                              <button
                                type="button"
                                className="btn-xs btn-secondary"
                                onClick={() => setConfirmDeleteModelId(null)}
                              >
                                Cancel
                              </button>
                              <button
                                type="button"
                                className="btn-xs btn-danger"
                                onClick={() => {
                                  setConfirmDeleteModelId(null);
                                  onDeleteUserModel(m.assetId);
                                }}
                              >
                                Confirm
                              </button>
                            </div>
                          ) : (
                            <button
                              type="button"
                              className="mini-toggle"
                              title={`Delete ${m.filename}`}
                              aria-label={`Delete ${m.filename}`}
                              onClick={(e) => {
                                e.stopPropagation();
                                setConfirmDeleteModelId(m.assetId);
                              }}
                            >
                              <IconTrash size={12} />
                            </button>
                          )}
                        </div>
                      ))}
                    </>
                  )}

                  <div className="popover-divider" />
                  <button
                    type="button"
                    className="popover-item popover-import-btn"
                    onClick={() => {
                      setModelMenuOpen(false);
                      topMeshInputRef.current?.click();
                    }}
                  >
                    <IconUpload size={13} />
                    <span>Import Mesh (.fbx / .glb / .obj)</span>
                  </button>
                </div>
              )}
            </div>
          </div>

          <div className="topbar-group">
            <div className="cam-slot-group" role="group" aria-label="Camera Slots">
              {[0, 1, 2].map((idx) => {
                const hasSlot = state.camera.slots[idx] !== null;
                return (
                  <button
                    key={idx}
                    type="button"
                    className={`slot-btn tnum ${hasSlot ? "has-saved" : ""}`}
                    title={`Camera Slot ${idx + 1}: Click to recall · Shift+Click to save`}
                    onClick={(e) => onCameraSlotClick(idx, e.shiftKey)}
                  >
                    {idx + 1}
                  </button>
                );
              })}
            </div>

            <div className="angle-picker" ref={anglePickerRef}>
              <button
                type="button"
                className={`topbar-text-btn ${angleMenuOpen ? "is-active" : ""}`}
                aria-expanded={angleMenuOpen}
                aria-haspopup="menu"
                title="Quick Camera Angles"
                onClick={() => setAngleMenuOpen((v) => !v)}
              >
                <span>Angles</span>
                <IconChevronDown size={11} />
              </button>
              {angleMenuOpen && (
                <div
                  className="angle-popover"
                  role="menu"
                  aria-label="Quick Camera Angles"
                  onPointerDown={(e) => e.stopPropagation()}
                >
                  {CAMERA_ANGLE_PRESETS.map((preset) => (
                    <button
                      key={preset.id}
                      type="button"
                      role="menuitem"
                      className="popover-item"
                      onClick={() => {
                        onApplyCameraAngle(preset.id);
                        setAngleMenuOpen(false);
                      }}
                    >
                      {preset.label}
                    </button>
                  ))}
                </div>
              )}
            </div>

            <button
              type="button"
              className={`topbar-text-btn tnum ${abActive ? "is-pinned" : ""}`}
              aria-pressed={abActive}
              title={`A/B Compare (${shortcuts.abCompare ?? "\\"}) · Shift+Click: Store A${
                abHasSnapshot ? " (Saved)" : ""
              }`}
              onClick={(e) => onToggleAbCompare(e.shiftKey)}
            >
              A/B
            </button>

            <StudioTooltip label={`Undo (${shortcuts.undo ?? "Ctrl+Z"})`}>
              <button
                type="button"
                className="topbar-icon-btn"
                disabled={!canUndo}
                aria-label="Undo"
                onClick={onUndo}
              >
                <IconUndo size={14} />
              </button>
            </StudioTooltip>
            <StudioTooltip label={`Redo (${shortcuts.redo ?? "Ctrl+Shift+Z"})`}>
              <button
                type="button"
                className="topbar-icon-btn"
                disabled={!canRedo}
                aria-label="Redo"
                onClick={onRedo}
              >
                <IconRedo size={14} />
              </button>
            </StudioTooltip>

            <StudioTooltip
              label={
                isMatcap
                  ? "Light Gizmos disabled in MatCap (baked lighting)"
                  : `Toggle 3D Light Gizmos (${shortcuts.toggleGizmos ?? "G"})`
              }
            >
              <button
                type="button"
                className={`topbar-icon-btn ${state.ui.gizmos_visible && !isMatcap ? "is-pinned" : ""}`}
                disabled={isMatcap}
                aria-label="Toggle Light Gizmos"
                aria-pressed={state.ui.gizmos_visible && !isMatcap}
                onClick={onToggleGizmosVisible}
              >
                <IconGizmo size={14} />
              </button>
            </StudioTooltip>

            <StudioTooltip label={`Pin Always on Top (${shortcuts.togglePin ?? "Ctrl+Shift+P"})`}>
              <button
                type="button"
                className={`topbar-icon-btn ${pinnedOnTop ? "is-pinned" : ""}`}
                aria-label="Pin Always on Top"
                aria-pressed={pinnedOnTop}
                onClick={onTogglePin}
              >
                <IconPin size={14} />
              </button>
            </StudioTooltip>

            <StudioTooltip label={`Borderless Compact (${shortcuts.toggleCompact ?? "Ctrl+Shift+M"})`}>
              <button
                type="button"
                className="topbar-icon-btn"
                aria-label="Switch to Compact Floating Mode"
                onClick={onToggleCompact}
              >
                <IconCompact size={14} />
              </button>
            </StudioTooltip>

            <StudioTooltip label={`Copy Transparent PNG + Scene Card (${shortcuts.copyPng ?? "Ctrl+C"})`}>
              <button
                type="button"
                className="topbar-icon-btn"
                aria-label="Copy Transparent PNG"
                onClick={onCopyPngClipboard}
              >
                <IconCopy size={14} />
              </button>
            </StudioTooltip>

            <div className="export-menu-wrap" ref={exportMenuRef}>
              <StudioTooltip label="Export PNG, Contact Sheet, or Load PNG Card">
                <button
                  type="button"
                  className={`topbar-text-btn ${exportMenuOpen ? "is-active" : ""}`}
                  aria-label="Export Menu"
                  aria-expanded={exportMenuOpen}
                  aria-haspopup="menu"
                  onClick={() => setExportMenuOpen((v) => !v)}
                >
                  <IconDownload size={13} />
                  <IconChevronDown size={11} />
                </button>
              </StudioTooltip>
              {exportMenuOpen && (
                <div
                  className="export-menu-popover"
                  role="menu"
                  aria-label="PNG and Contact Sheet Export"
                  onPointerDown={(e) => e.stopPropagation()}
                >
                  <button
                    type="button"
                    role="menuitem"
                    className="export-menu-item"
                    onClick={() => {
                      setExportMenuOpen(false);
                      onCopyPngClipboard();
                    }}
                  >
                    <span>Copy Transparent PNG</span>
                    <span className="export-menu-kbd">{shortcuts.copyPng ?? "Ctrl+C"}</span>
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    className="export-menu-item"
                    onClick={() => {
                      setExportMenuOpen(false);
                      onCopyContactSheet();
                    }}
                  >
                    <span>Copy 3-Slot Contact Sheet</span>
                  </button>
                  <div className="popover-divider" />
                  <button
                    type="button"
                    role="menuitem"
                    className="export-menu-item"
                    onClick={() => {
                      setExportMenuOpen(false);
                      onExportPng();
                    }}
                  >
                    <span>Save PNG (Scene Card)</span>
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    className="export-menu-item"
                    onClick={() => {
                      setExportMenuOpen(false);
                      onExportContactSheet();
                    }}
                  >
                    <span>Export Contact Sheet PNG</span>
                  </button>
                  <div className="popover-divider" />
                  <button
                    type="button"
                    role="menuitem"
                    className="export-menu-item"
                    onClick={() => {
                      setExportMenuOpen(false);
                      topPngCardInputRef.current?.click();
                    }}
                  >
                    <span>Load PNG Preset Card…</span>
                  </button>
                </div>
              )}
            </div>

            <StudioTooltip label="Studio Settings (Ctrl+,)">
              <button
                type="button"
                className="topbar-icon-btn"
                aria-label="Open Settings"
                onClick={onOpenSettings}
              >
                <IconSettings size={14} />
              </button>
            </StudioTooltip>
          </div>
        </div>
      )}

      {(soloedLight || allMuted) && (
        <button
          type="button"
          className="viewport-solo-pill tnum"
          title="Click to restore all lights"
          onClick={onClearSoloMute}
        >
          {soloedLight
            ? `SOLO: ${compactLightName(soloedLight, state.lighting.lights.indexOf(soloedLight)).toUpperCase()} · Click to unsolo`
            : "ALL LIGHTS MUTED · Click to unmute"}
        </button>
      )}

      {toastMessage && (
        <div className="viewport-toast" role="status">
          {toastMessage}
        </div>
      )}

      {/* Native / Fallback 3D Viewport Canvas (No double-click reset) */}
      <canvas
        ref={canvasRef}
        className="viewport-canvas"
        aria-label="3D Lighting and Value Viewport"
        onPointerDown={handleCanvasPointerDown}
        onPointerMove={handleCanvasPointerMove}
        onPointerUp={handleCanvasPointerUp}
        onPointerCancel={handleCanvasPointerUp}
        onContextMenu={(e) => e.preventDefault()}
        onWheel={(e) => {
          const { x, y, w, h } = getLocalCoords(e);
          onViewportWheel(e.deltaY, x, y, w, h);
        }}
      />

      {showHoverTooltip && hoverInfo && (
        <div
          className="gizmo-hover-readout tnum"
          style={{
            left: `${hoverInfo.screenX}px`,
            top: `${Math.max(26, hoverInfo.screenY - 24)}px`,
          }}
        >
          {KIND_LABELS[hoverInfo.kind] ?? "Light"} · {hoverInfo.kelvin}K · {hoverInfo.intensityPct}%
          {hoverInfo.occluded ? " · Back" : ""}
        </div>
      )}

      {showDragIntensityBadge && hoverInfo && (
        <div
          className="gizmo-drag-readout tnum"
          style={{
            left: `${hoverInfo.screenX}px`,
            top: `${Math.max(22, hoverInfo.screenY - 22)}px`,
          }}
        >
          {hoverInfo.intensityPct}%
        </div>
      )}

      {fingerDragVisual && (
        <div
          className="finger-drag-arc-overlay"
          style={{
            left: `${
              fingerDragVisual.mode === "ik" && fingerDragVisual.targetX !== undefined
                ? fingerDragVisual.targetX
                : fingerDragVisual.anchorX
            }px`,
            top: `${
              fingerDragVisual.mode === "ik" && fingerDragVisual.targetY !== undefined
                ? fingerDragVisual.targetY
                : fingerDragVisual.anchorY
            }px`,
          }}
          aria-hidden="true"
        >
          {fingerDragVisual.mode === "ik" ? (
            <div
              className={`finger-drag-ik-reticle ${
                fingerDragVisual.snapped ? "is-snapped" : ""
              }`}
            />
          ) : (
            <svg width="56" height="56" viewBox="0 0 56 56" className="finger-drag-arc-svg">
              <path
                d={describeArcPath(28, 28, 20, 145, 395)}
                className="finger-drag-arc-track"
              />
              {fingerDragVisual.progress01 > 0.01 && (
                <path
                  d={describeArcPath(
                    28,
                    28,
                    20,
                    145,
                    145 + Math.max(2, Math.min(250, fingerDragVisual.progress01 * 250))
                  )}
                  className="finger-drag-arc-fill"
                />
              )}
            </svg>
          )}
          <span className="finger-drag-readout tnum">{fingerDragVisual.readout}</span>
        </div>
      )}

      {ctxMenu && ctxLight && (
        <div
          className="gizmo-context-menu"
          style={{ left: `${ctxMenu.x}px`, top: `${ctxMenu.y}px` }}
          onPointerDown={(e) => e.stopPropagation()}
        >
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              onToggleLightSolo(ctxMenu.lightIdx);
              setCtxMenu(null);
            }}
          >
            {ctxLight.solo ? "Unsolo" : "Solo"}
          </button>
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              onToggleLightMute(ctxMenu.lightIdx);
              setCtxMenu(null);
            }}
          >
            {ctxLight.muted ? "Unmute" : "Mute"}
          </button>
          <div className="ctx-divider" />
          {(["key", "fill", "rim", "area", "point"] as const).map((k) => (
            <button
              key={k}
              type="button"
              className={`ctx-item ${ctxLight.kind === k ? "is-active" : ""}`}
              onClick={() => {
                onSetLightKind(ctxMenu.lightIdx, k);
                setCtxMenu(null);
              }}
            >
              Type: {k.charAt(0).toUpperCase() + k.slice(1)}
            </button>
          ))}
        </div>
      )}

      {pickedPixel?.valid && (
        <div className="eyedropper-readout tnum">
          <button
            type="button"
            className="eyedropper-copy-btn"
            title="Click to copy hex color"
            onClick={() => onCopyPickedHex(pickedPixel.hex)}
          >
            <span
              className="eyedropper-swatch"
              style={{ backgroundColor: pickedPixel.hex }}
              aria-hidden="true"
            />
            <span>
              {pickedPixel.hex} · L {Math.round(pickedPixel.oklabLPct)}% · H{" "}
              {Math.round(pickedPixel.hDeg)}° S {Math.round(pickedPixel.sPct)}%
            </span>
          </button>
          <button
            type="button"
            className="eyedropper-clear-btn"
            aria-label="Clear picked color"
            title="Clear picked color"
            onClick={onClearPickedPixel}
          >
            <IconClose size={11} />
          </button>
        </div>
      )}

      {!compactMode && !onboardingDismissed && (
        <button
          type="button"
          className="onboarding-hint"
          title="Click to dismiss hint"
          onClick={onDismissOnboarding}
        >
          Drag: camera · Space/Shift+Drag: pan · Alt+Drag: light · Drop .glb/.hdr/.png Card · G: gizmos
        </button>
      )}

      {compactMode ? (
        <>
          {/* Compact Spring Light Drawer */}
          {compactLightOpen && (
            <div
              ref={compactDrawerRef}
              className="compact-light-drawer"
              role="dialog"
              aria-label="Compact Light Controls"
              onPointerDown={(e) => e.stopPropagation()}
            >
              <div className="compact-drawer-head">
                <div className="seg-group" role="group" aria-label="Select Light">
                  {state.lighting.lights.map((light, idx) => (
                    <button
                      key={light.id}
                      type="button"
                      className={`seg-btn ${activeCompactLight.id === light.id ? "is-active" : ""}`}
                      onClick={() => onSelectLight(light.id)}
                    >
                      {compactLightName(light, idx)}
                    </button>
                  ))}
                </div>
                <div className="seg-group" role="group" aria-label="Color Mode">
                  <button
                    type="button"
                    className={`seg-btn ${compactColorMode === "kelvin" ? "is-active" : ""}`}
                    onClick={() =>
                      onUpdateLight(activeCompactLight.id, {
                        color_mode: "kelvin",
                        tint_rgb: [1, 1, 1],
                      })
                    }
                  >
                    K
                  </button>
                  <button
                    type="button"
                    className={`seg-btn ${compactColorMode === "rgb" ? "is-active" : ""}`}
                    onClick={() => {
                      const isNeutralTint =
                        Math.abs(activeCompactLight.tint_rgb[0] - 1) < 1e-3 &&
                        Math.abs(activeCompactLight.tint_rgb[1] - 1) < 1e-3 &&
                        Math.abs(activeCompactLight.tint_rgb[2] - 1) < 1e-3;
                      const seeded = isNeutralTint
                        ? hexToLinearRgb(kelvinToSrgbHex(activeCompactLight.kelvin))
                        : activeCompactLight.tint_rgb;
                      onUpdateLight(activeCompactLight.id, {
                        color_mode: "rgb",
                        tint_rgb: seeded,
                      });
                    }}
                  >
                    RGB
                  </button>
                </div>
              </div>

              <div className="compact-drawer-color-row">
                <ColorSwatchInput
                  compact
                  value={compactSwatchHex}
                  ariaLabel="Compact Light Color"
                  onDragStart={onSliderDragStart}
                  onDragEnd={onSliderDragEnd}
                  onChange={(hex) =>
                    onUpdateLight(activeCompactLight.id, {
                      color_mode: "rgb",
                      tint_rgb: hexToLinearRgb(hex),
                    })
                  }
                />
                <label className="compact-always-check">
                  <input
                    type="checkbox"
                    checked={!state.ui.gizmos_auto_hide}
                    onChange={onToggleGizmosAlwaysVisible}
                  />
                  <span>Always Show Orb</span>
                </label>
              </div>

              <ScrubSlider
                compact
                label="Intensity"
                value={Math.round(activeCompactLight.intensity * 50)}
                min={0}
                max={300}
                step={5}
                defaultValue={100}
                unit="%"
                onDragStart={onSliderDragStart}
                onDragEnd={onSliderDragEnd}
                onChange={(pct) =>
                  onUpdateLight(activeCompactLight.id, { intensity: pct / 50 })
                }
              />

              {compactColorMode === "kelvin" && (
                <ScrubSlider
                  compact
                  label="Kelvin"
                  value={activeCompactLight.kelvin}
                  min={1800}
                  max={12000}
                  step={50}
                  defaultValue={5600}
                  unit="K"
                  highlight
                  onDragStart={onSliderDragStart}
                  onDragEnd={onSliderDragEnd}
                  onChange={(v) =>
                    onUpdateLight(activeCompactLight.id, {
                      color_mode: "kelvin",
                      kelvin: Math.round(v),
                      tint_rgb: [1, 1, 1],
                    })
                  }
                />
              )}

              <div className="compact-presets-row">
                {CLASSIC_PRESETS.map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    className={`compact-preset-btn ${
                      state.lighting.active_preset_id === p.id ? "is-active" : ""
                    }`}
                    onClick={() => onApplyClassic(p.id)}
                  >
                    {p.short}
                  </button>
                ))}
              </div>
            </div>
          )}

          {/* Compact Study Quick Popover */}
          {compactStudyOpen && (
            <div
              ref={studyPopoverRef}
              className="compact-study-popover"
              role="dialog"
              aria-label="Compact Study Modes"
              onPointerDown={(e) => e.stopPropagation()}
            >
              <button
                type="button"
                className={`compact-study-item ${
                  state.value_study.value_mode === "off" ? "is-active" : ""
                }`}
                onClick={() => onSetValueMode("off")}
              >
                Full Color
              </button>
              <button
                type="button"
                className={`compact-study-item ${
                  state.value_study.value_mode === "oklab" ? "is-active" : ""
                }`}
                onClick={() =>
                  onSetValueMode(state.value_study.value_mode === "oklab" ? "off" : "oklab")
                }
              >
                OKLab Gray
              </button>
              <button
                type="button"
                className={`compact-study-item ${
                  state.value_study.value_mode === "notan_2t" ? "is-active" : ""
                }`}
                onClick={() =>
                  onSetValueMode(
                    state.value_study.value_mode === "notan_2t" ? "off" : "notan_2t"
                  )
                }
              >
                Notan 2-Tone
              </button>
              <button
                type="button"
                className={`compact-study-item ${
                  state.value_study.value_mode === "notan_3t" ? "is-active" : ""
                }`}
                onClick={() =>
                  onSetValueMode(
                    state.value_study.value_mode === "notan_3t" ? "off" : "notan_3t"
                  )
                }
              >
                Notan 3-Tone
              </button>
              <button
                type="button"
                disabled={isMatcap}
                className={`compact-study-item ${
                  state.value_study.terminator_enabled && !isMatcap ? "is-active" : ""
                }`}
                onClick={onToggleTerminator}
              >
                Terminator
              </button>
              <button
                type="button"
                className={`compact-study-item ${
                  state.value_study.squint_enabled ? "is-active" : ""
                }`}
                onClick={onToggleSquint}
              >
                Squint Blur
              </button>
              <button
                type="button"
                className={`compact-study-item ${
                  state.material.planar_shading ? "is-active" : ""
                }`}
                onClick={onTogglePlanar}
              >
                Planar Facets
              </button>
            </div>
          )}

          {/* Compact 6-Icon Single-Row Dock (Zero Horizontal Scrollbar) */}
          <div
            className={`compact-dock ${
              stageHover || compactLightOpen || compactStudyOpen || modelMenuOpen || ctxMenu !== null
                ? "is-visible"
                : ""
            }`}
            role="toolbar"
            aria-label="Compact Studio Dock"
          >
            <button
              type="button"
              data-compact-light-trigger="true"
              className={`compact-dock-btn ${compactLightOpen ? "is-active" : ""}`}
              title={`Light Controls (${shortcuts.toggleCompactLight ?? "K"})`}
              aria-label="Light Controls"
              aria-expanded={compactLightOpen}
              onClick={() => {
                setCompactStudyOpen(false);
                onToggleCompactLight();
              }}
            >
              <IconLight size={15} />
            </button>
            <button
              type="button"
              disabled={isMatcap}
              className={`compact-dock-btn ${state.ui.gizmos_visible && !isMatcap ? "is-active" : ""}`}
              title={
                isMatcap
                  ? "Light Gizmos disabled in MatCap"
                  : `Toggle Light Gizmos (${shortcuts.toggleGizmos ?? "G"})`
              }
              aria-label="Toggle Light Gizmos"
              aria-pressed={state.ui.gizmos_visible && !isMatcap}
              onClick={onToggleGizmosVisible}
            >
              <IconGizmo size={15} />
            </button>
            <button
              type="button"
              data-compact-study-trigger="true"
              className={`compact-dock-btn ${
                compactStudyOpen || state.value_study.value_mode !== "off" ? "is-active" : ""
              }`}
              title={`Value Study Modes (${shortcuts.valueCycle ?? "V"})`}
              aria-label="Value Study Modes"
              aria-expanded={compactStudyOpen}
              onClick={() => {
                if (compactLightOpen) onCloseCompactLight();
                setCompactStudyOpen((v) => !v);
              }}
            >
              <IconNotan size={15} />
            </button>
            <button
              type="button"
              className={`compact-dock-btn ${state.camera.flip_h ? "is-active" : ""}`}
              title={`Flip Horizontal (${shortcuts.flipH ?? "M"})`}
              aria-label="Flip Horizontal"
              aria-pressed={state.camera.flip_h}
              onClick={onToggleFlipH}
            >
              <IconFlipH size={15} />
            </button>
            <button
              type="button"
              className={`compact-dock-btn ${state.camera.locked ? "is-active" : ""}`}
              title={`Lock Camera (${shortcuts.toggleCameraLock ?? "L"})`}
              aria-label="Lock Camera"
              aria-pressed={state.camera.locked}
              onClick={onToggleCameraLock}
            >
              {state.camera.locked ? <IconLock size={15} /> : <IconUnlock size={15} />}
            </button>
            <button
              type="button"
              className="compact-dock-btn"
              title={`Copy Transparent PNG (${shortcuts.copyPng ?? "Ctrl+C"})`}
              aria-label="Copy Transparent PNG"
              onClick={onCopyPngClipboard}
            >
              <IconCopy size={15} />
            </button>
          </div>
        </>
      ) : (
        /* Full Studio Bottom HUD */
        <div
          className="hud-floating-bar"
          role="toolbar"
          aria-label="Studio Viewport Controls"
          onWheel={(e) => {
            const el = e.currentTarget;
            if (el.scrollWidth > el.clientWidth && Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
              e.stopPropagation();
              el.scrollLeft += e.deltaY;
            }
          }}
        >
          <div className="seg-group" role="group" aria-label="UI Mode">
            <button
              type="button"
              className={`seg-btn ${isSimple ? "is-active" : ""}`}
              onClick={() => onSetMode("simple")}
            >
              Simple
            </button>
            <button
              type="button"
              className={`seg-btn ${!isSimple ? "is-active" : ""}`}
              onClick={() => onSetMode("advanced")}
            >
              Advanced
            </button>
          </div>

          <span className="hud-hairline" aria-hidden="true" />

          {isSimple ? (
            <>
              <button
                type="button"
                className={`hud-btn ${
                  state.value_study.value_mode === "oklab" ? "is-active" : ""
                }`}
                aria-pressed={state.value_study.value_mode === "oklab"}
                title={`Cycle Value Mode (${shortcuts.valueCycle ?? "V"})`}
                onClick={() =>
                  onSetValueMode(
                    state.value_study.value_mode === "oklab" ? "off" : "oklab"
                  )
                }
              >
                <IconCircle size={13} />
                <span>OKLab</span>
              </button>
              <button
                type="button"
                className={`hud-btn ${
                  state.value_study.value_mode === "notan_3t" ? "is-active" : ""
                }`}
                aria-pressed={state.value_study.value_mode === "notan_3t"}
                title="Toggle 3-Tone Notan"
                onClick={() =>
                  onSetValueMode(
                    state.value_study.value_mode === "notan_3t" ? "off" : "notan_3t"
                  )
                }
              >
                <IconNotan size={13} />
                <span>Notan</span>
              </button>
              <button
                type="button"
                className={`hud-btn ${state.value_study.squint_enabled ? "is-active" : ""}`}
                aria-pressed={state.value_study.squint_enabled}
                title={`Squint Blur (${shortcuts.toggleSquint ?? "Q"})`}
                onClick={onToggleSquint}
              >
                <IconSquint size={13} />
                <span>Squint</span>
              </button>
            </>
          ) : (
            <>
              {VALUE_MODES_ADV.map((vm) => (
                <button
                  key={vm.id}
                  type="button"
                  className={`hud-btn ${
                    state.value_study.value_mode === vm.id ? "is-active" : ""
                  }`}
                  aria-pressed={state.value_study.value_mode === vm.id}
                  title={`Value Mode: ${vm.label} (Cycle: ${shortcuts.valueCycle ?? "V"})`}
                  onClick={() => onSetValueMode(vm.id)}
                >
                  {vm.label}
                </button>
              ))}
              <StudioTooltip
                label={
                  isMatcap
                    ? "Terminator disabled in MatCap (baked lighting)"
                    : `Shadow Terminator Line (${shortcuts.toggleTerminator ?? "T"})`
                }
                placement="top"
              >
                <button
                  type="button"
                  disabled={isMatcap}
                  className={`hud-btn ${
                    state.value_study.terminator_enabled && !isMatcap ? "is-active" : ""
                  }`}
                  aria-pressed={state.value_study.terminator_enabled && !isMatcap}
                  onClick={onToggleTerminator}
                >
                  <IconTerminator size={13} />
                  <span>Term</span>
                </button>
              </StudioTooltip>
              <StudioTooltip label={`Squint Blur (${shortcuts.toggleSquint ?? "Q"})`} placement="top">
                <button
                  type="button"
                  className={`hud-btn ${state.value_study.squint_enabled ? "is-active" : ""}`}
                  aria-pressed={state.value_study.squint_enabled}
                  onClick={onToggleSquint}
                >
                  <IconSquint size={13} />
                  <span>Squint</span>
                </button>
              </StudioTooltip>

              <span className="hud-hairline" aria-hidden="true" />

              <button
                type="button"
                className="hud-btn"
                title="Cycle Portrait Lens (24 / 35 / 50 / 85 / 135mm)"
                onClick={onCycleFocalLength}
              >
                <IconLens size={13} />
                <span className="tnum">{state.camera.focal_length_mm}mm</span>
              </button>
              <button
                type="button"
                className={`hud-btn ${
                  state.camera.projection === "ortho" ? "is-active" : ""
                }`}
                aria-pressed={state.camera.projection === "ortho"}
                title={`Toggle Perspective / Orthographic (${shortcuts.toggleOrtho ?? "O"})`}
                onClick={() =>
                  onSetProjection(
                    state.camera.projection === "ortho" ? "perspective" : "ortho"
                  )
                }
              >
                {state.camera.projection === "ortho" ? "Ortho" : "Persp"}
              </button>
              <button
                type="button"
                className={`hud-btn ${
                  state.ui.calibrated_gray_frame ? "is-active" : ""
                }`}
                aria-pressed={state.ui.calibrated_gray_frame}
                title="Toggle 50% Gray Calibration Frame"
                onClick={onToggleGrayFrame}
              >
                <IconFrame size={13} />
              </button>
            </>
          )}

          <span className="hud-hairline" aria-hidden="true" />

          <button
            type="button"
            className={`hud-btn ${state.camera.flip_h ? "is-active" : ""}`}
            aria-pressed={state.camera.flip_h}
            title={`Flip Horizontal (${shortcuts.flipH ?? "M"})`}
            onClick={onToggleFlipH}
          >
            <IconFlipH size={13} />
          </button>

          <button
            type="button"
            className={`hud-btn ${state.camera.locked ? "is-active" : ""}`}
            aria-pressed={state.camera.locked}
            title={`Lock Camera (${shortcuts.toggleCameraLock ?? "L"})`}
            onClick={onToggleCameraLock}
          >
            {state.camera.locked ? <IconLock size={13} /> : <IconUnlock size={13} />}
          </button>

          <button
            type="button"
            className={`hud-btn ${eyedropperActive ? "is-active" : ""}`}
            aria-pressed={eyedropperActive}
            title={`Pixel Value Eyedropper (${shortcuts.toggleEyedropper ?? "I"})`}
            onClick={onToggleEyedropper}
          >
            <IconEyedropper size={13} />
          </button>

          <button
            type="button"
            className={`hud-btn ${grayActive ? "is-active" : ""}`}
            aria-pressed={grayActive}
            title="Calibrated 50% Gray Backdrop (#808080)"
            onClick={onToggleGrayBackdrop}
          >
            <span className="gray-swatch" aria-hidden="true" />
            <span className="tnum">N5</span>
          </button>

          <button
            type="button"
            className="hud-btn"
            aria-label={
              state.ui.theme === "dark_studio"
                ? "Switch to Light Clay"
                : "Switch to Dark Studio"
            }
            title="Toggle Studio Theme"
            onClick={onToggleTheme}
          >
            {state.ui.theme === "dark_studio" ? <IconSun size={13} /> : <IconMoon size={13} />}
          </button>

          <button
            type="button"
            className="hud-btn"
            title={`Reset Camera View Only (${shortcuts.resetCamera ?? "R"})`}
            onClick={onResetCamera}
          >
            <IconReset size={13} />
            <span>Reset Cam</span>
          </button>
        </div>
      )}

      {compactMode && (
        <button
          type="button"
          className="compact-resize-grip"
          aria-label="Resize Floating Window"
          title="Drag corner to resize"
          onPointerDown={(e) => {
            e.stopPropagation();
            onStartWindowResizeSE();
          }}
        />
      )}
    </main>
  );
};

export const ViewportCanvas = React.memo(ViewportCanvasInner);
