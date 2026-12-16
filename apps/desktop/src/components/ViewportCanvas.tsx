import React, { useEffect, useRef, useState } from "react";
import {
  hexToLinearRgb,
  kelvinToSrgbHex,
  linearRgbToHex,
} from "../lib/colorUtils";
import type {
  GizmoHoverInfo,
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
  BUILTIN_HEAD_MODELS,
  CLASSIC_PRESETS,
  PRIMITIVE_MODELS,
} from "./InspectorPanel";
import { ScrubSlider } from "./ScrubSlider";

interface ContextMenuState {
  lightIdx: number;
  x: number;
  y: number;
}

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
  hoverInfo: GizmoHoverInfo | null;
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
    ctrlHeld: boolean
  ) => "gizmo" | "camera" | "pan" | "locked";
  onViewportPointerUp: () => void;
  onViewportWheel: (
    deltaY: number,
    xLogical: number,
    yLogical: number,
    viewW: number,
    viewH: number
  ) => void;
  onOrbitCamera: (dx: number, dy: number) => void;
  onPanCamera: (dx: number, dy: number) => void;
  onSelectLight: (lightId: string) => void;
  onUpdateLight: (lightId: string, patch: Partial<LightEntry>) => void;
  onApplyClassic: (presetId: string) => void;
  onToggleLightSolo: (lightIdx: number) => void;
  onToggleLightMute: (lightIdx: number) => void;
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
  onCycleFocalLength: () => void;
  onSetProjection: (proj: ProjectionMode) => void;
  onResetCamera: () => void;
  onTogglePin: () => void;
  onToggleCompact: () => void;
  onWindowOpacityChange: (opacity: number) => void;
  onStartWindowDrag: () => void;
  onStartWindowResizeSE: () => void;
  onCopyPngClipboard: () => void;
  onExportPng: () => void;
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
  custom: "Custom",
};

const KIND_LABELS: Readonly<Record<number, string>> = {
  0: "Key",
  1: "Fill",
  2: "Rim",
  3: "Area",
  4: "Point",
};

type DragMode = "camera" | "pan" | "gizmo" | null;

function resolveAssetDisplayName(assetId: string, userModels: UserModelInfo[]): string {
  const head = BUILTIN_HEAD_MODELS.find((m) => m.id === assetId);
  if (head) return head.label;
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

export const ViewportCanvas: React.FC<ViewportCanvasProps> = ({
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
  hoverInfo,
  onViewportPointerEnter,
  onViewportPointerLeave,
  onViewportPointerMove,
  onViewportPointerDown,
  onViewportPointerUp,
  onViewportWheel,
  onOrbitCamera,
  onPanCamera,
  onSelectLight,
  onUpdateLight,
  onApplyClassic,
  onToggleLightSolo,
  onToggleLightMute,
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
  onCycleFocalLength,
  onSetProjection,
  onResetCamera,
  onTogglePin,
  onToggleCompact,
  onWindowOpacityChange,
  onStartWindowDrag,
  onStartWindowResizeSE,
  onCopyPngClipboard,
  onExportPng,
  onDropFiles,
}) => {
  const stageRef = useRef<HTMLElement | null>(null);
  const modelPickerRef = useRef<HTMLDivElement | null>(null);
  const compactDrawerRef = useRef<HTMLDivElement | null>(null);
  const studyPopoverRef = useRef<HTMLDivElement | null>(null);
  const topMeshInputRef = useRef<HTMLInputElement | null>(null);
  const dragModeRef = useRef<DragMode>(null);
  const lastPosRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 });

  const [stageHover, setStageHover] = useState(false);
  const [showOnboarding, setShowOnboarding] = useState(true);
  const [ctxMenu, setCtxMenu] = useState<ContextMenuState | null>(null);
  const [modelMenuOpen, setModelMenuOpen] = useState(false);
  const [compactStudyOpen, setCompactStudyOpen] = useState(false);

  const isSimple = state.ui.mode === "simple";
  const grayActive =
    state.ui.calibrated_gray_backdrop || state.ui.theme === "editorial_light";
  const assetLabel = resolveAssetDisplayName(state.asset.asset_id, userModels);
  const matLabel = MATERIAL_LABELS[state.material.preset] ?? state.material.preset;

  const activeCompactLight =
    state.lighting.lights.find((l) => l.id === selectedLightId) ?? state.lighting.lights[0];
  const compactColorMode = activeCompactLight.color_mode ?? "kelvin";
  const compactSwatchHex =
    compactColorMode === "rgb"
      ? linearRgbToHex(activeCompactLight.tint_rgb)
      : kelvinToSrgbHex(activeCompactLight.kelvin);

  useEffect(() => {
    if (!modelMenuOpen && !compactLightOpen && !compactStudyOpen) return;
    const onPointerDownOutside = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (modelMenuOpen && modelPickerRef.current && !modelPickerRef.current.contains(target)) {
        setModelMenuOpen(false);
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
      if (modelMenuOpen) setModelMenuOpen(false);
      if (compactStudyOpen) setCompactStudyOpen(false);
      if (compactLightOpen) onCloseCompactLight();
    };
    window.addEventListener("pointerdown", onPointerDownOutside, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("pointerdown", onPointerDownOutside, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [modelMenuOpen, compactLightOpen, compactStudyOpen, onCloseCompactLight]);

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
    const el = canvasRef.current ?? stageRef.current;
    const rect = el?.getBoundingClientRect();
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
    setShowOnboarding(false);
    setModelMenuOpen(false);
    const { x, y, w, h } = getLocalCoords(e);

    if (eyedropperActive && e.button === 0) {
      onCommitPickedPixel(x, y, w, h);
      return;
    }

    if (e.button === 2) {
      const res = onViewportPointerDown(x, y, w, h, 2, e.shiftKey, e.altKey, e.ctrlKey);
      if (res === "gizmo" && hoverInfo && hoverInfo.selectedLightIdx >= 0) {
        setCtxMenu({ lightIdx: hoverInfo.selectedLightIdx, x, y });
      }
      return;
    }

    e.currentTarget.setPointerCapture(e.pointerId);
    lastPosRef.current = { x: e.clientX, y: e.clientY };

    if (e.button === 1) {
      dragModeRef.current = state.camera.locked ? null : "pan";
      return;
    }

    const mode = onViewportPointerDown(
      x,
      y,
      w,
      h,
      e.button,
      e.shiftKey,
      e.altKey,
      e.ctrlKey
    );
    dragModeRef.current = mode === "locked" ? null : mode;
  };

  const handleCanvasPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const { x, y, w, h } = getLocalCoords(e);
    if (eyedropperActive && e.buttons === 0) {
      onPickPixelAt(x, y, w, h);
      return;
    }
    const mode = dragModeRef.current;
    if (mode === "camera") {
      const dx = e.clientX - lastPosRef.current.x;
      const dy = e.clientY - lastPosRef.current.y;
      lastPosRef.current = { x: e.clientX, y: e.clientY };
      onOrbitCamera(dx * 0.45, dy * 0.35);
      return;
    }
    if (mode === "pan") {
      const dx = e.clientX - lastPosRef.current.x;
      const dy = e.clientY - lastPosRef.current.y;
      lastPosRef.current = { x: e.clientX, y: e.clientY };
      onPanCamera(-dx * 0.004, dy * 0.004);
      return;
    }
    lastPosRef.current = { x: e.clientX, y: e.clientY };
    onViewportPointerMove(x, y, w, h, e.shiftKey, e.altKey, e.ctrlKey);
  };

  const handleCanvasPointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (dragModeRef.current === "gizmo") {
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
      } ${compactMode ? "is-compact" : ""} ${eyedropperActive ? "is-eyedropper" : ""}`}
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

      {compactMode ? (
        /* Compact Frameless Top Drag Strip (single-click drag only; double-click never maximizes) */
        <div
          className={`compact-title-strip ${
            stageHover || compactLightOpen || compactStudyOpen ? "is-visible" : ""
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
          <div className="compact-brand-cluster">
            <IconBrand size={16} />
            <span className="compact-brand">Heliodon</span>
          </div>
          <div className="compact-strip-actions">
            <div className="compact-opacity-wrap">
              <ScrubSlider
                label="Opacity"
                value={Math.round(windowOpacity * 100)}
                min={25}
                max={100}
                step={1}
                unit="%"
                compact
                onChange={(pct) => onWindowOpacityChange(pct / 100)}
              />
            </div>
            <button
              type="button"
              className={`topbar-icon-btn ${pinnedOnTop ? "is-pinned" : ""}`}
              title="Pin Always on Top"
              aria-pressed={pinnedOnTop}
              onClick={onTogglePin}
            >
              <IconPin size={13} />
            </button>
            <button
              type="button"
              className="topbar-icon-btn"
              title="Expand to Full Studio"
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

                  {userModels.length > 0 && (
                    <>
                      <div className="popover-divider" />
                      <div className="popover-heading">Imported Models</div>
                      {userModels.map((m) => (
                        <div key={m.assetId} className="popover-item-row">
                          <button
                            type="button"
                            role="option"
                            aria-selected={state.asset.asset_id === m.assetId}
                            className={`popover-item ${
                              state.asset.asset_id === m.assetId ? "is-active" : ""
                            }`}
                            onClick={() => {
                              onSelectAsset(m.assetId);
                              setModelMenuOpen(false);
                            }}
                          >
                            {m.filename}
                          </button>
                          <button
                            type="button"
                            className="mini-toggle"
                            title={`Delete ${m.filename}`}
                            aria-label={`Delete ${m.filename}`}
                            onClick={(e) => {
                              e.stopPropagation();
                              onDeleteUserModel(m.assetId);
                            }}
                          >
                            <IconTrash size={12} />
                          </button>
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
            {!isSimple && (
              <div className="cam-slot-group" role="group" aria-label="Camera Slots">
                {[0, 1, 2].map((idx) => {
                  const hasSlot = state.camera.slots[idx] !== null;
                  return (
                    <button
                      key={idx}
                      type="button"
                      className={`slot-btn tnum ${hasSlot ? "has-saved" : ""}`}
                      title={`Slot ${idx + 1}: Click to recall · Shift+Click to save`}
                      onClick={(e) => onCameraSlotClick(idx, e.shiftKey)}
                    >
                      {idx + 1}
                    </button>
                  );
                })}
              </div>
            )}

            <button
              type="button"
              className="topbar-icon-btn"
              disabled={!canUndo}
              aria-label="Undo"
              title="Undo"
              onClick={onUndo}
            >
              <IconUndo size={14} />
            </button>
            <button
              type="button"
              className="topbar-icon-btn"
              disabled={!canRedo}
              aria-label="Redo"
              title="Redo"
              onClick={onRedo}
            >
              <IconRedo size={14} />
            </button>

            <button
              type="button"
              className={`topbar-icon-btn ${state.ui.gizmos_visible ? "is-pinned" : ""}`}
              aria-label="Toggle Light Gizmos"
              aria-pressed={state.ui.gizmos_visible}
              title="Toggle 3D Light Gizmos"
              onClick={onToggleGizmosVisible}
            >
              <IconGizmo size={14} />
            </button>

            <button
              type="button"
              className={`topbar-icon-btn ${pinnedOnTop ? "is-pinned" : ""}`}
              aria-label="Pin Always on Top"
              aria-pressed={pinnedOnTop}
              title="Pin Window Always on Top"
              onClick={onTogglePin}
            >
              <IconPin size={14} />
            </button>

            <button
              type="button"
              className="topbar-icon-btn"
              aria-label="Switch to Compact Floating Mode"
              title="Borderless Compact Mode (340×440)"
              onClick={onToggleCompact}
            >
              <IconCompact size={14} />
            </button>

            <button
              type="button"
              className="topbar-icon-btn"
              aria-label="Copy Transparent PNG"
              title="Copy Alpha PNG to Clipboard"
              onClick={onCopyPngClipboard}
            >
              <IconCopy size={14} />
            </button>

            <button
              type="button"
              className="topbar-icon-btn"
              aria-label="Export Transparent PNG"
              title="Save Transparent PNG"
              onClick={onExportPng}
            >
              <IconDownload size={14} />
            </button>

            <button
              type="button"
              className="topbar-icon-btn"
              aria-label="Open Settings"
              title="Studio Settings (Ctrl+,)"
              onClick={onOpenSettings}
            >
              <IconSettings size={14} />
            </button>
          </div>
        </div>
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

      {!compactMode && showOnboarding && (
        <button
          type="button"
          className="onboarding-hint"
          title="Click to dismiss hint"
          onClick={() => setShowOnboarding(false)}
        >
          Drag canvas: camera · Drag orb or Alt+Drag: light · Ctrl+Alt: highlight · G: gizmos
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
                unit="%"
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
                  unit="K"
                  highlight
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
                className={`compact-study-item ${
                  state.value_study.terminator_enabled ? "is-active" : ""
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
          <div className="compact-dock" role="toolbar" aria-label="Compact Studio Dock">
            <button
              type="button"
              data-compact-light-trigger="true"
              className={`compact-dock-btn ${compactLightOpen ? "is-active" : ""}`}
              title="Light Controls"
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
              className={`compact-dock-btn ${state.ui.gizmos_visible ? "is-active" : ""}`}
              title="Toggle Light Gizmos"
              aria-label="Toggle Light Gizmos"
              aria-pressed={state.ui.gizmos_visible}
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
              title="Value Study Modes"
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
              title="Flip Horizontal"
              aria-label="Flip Horizontal"
              aria-pressed={state.camera.flip_h}
              onClick={onToggleFlipH}
            >
              <IconFlipH size={15} />
            </button>
            <button
              type="button"
              className={`compact-dock-btn ${state.camera.locked ? "is-active" : ""}`}
              title="Lock Camera"
              aria-label="Lock Camera"
              aria-pressed={state.camera.locked}
              onClick={onToggleCameraLock}
            >
              {state.camera.locked ? <IconLock size={15} /> : <IconUnlock size={15} />}
            </button>
            <button
              type="button"
              className="compact-dock-btn"
              title="Copy Transparent PNG"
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
                  onClick={() => onSetValueMode(vm.id)}
                >
                  {vm.label}
                </button>
              ))}
              <button
                type="button"
                className={`hud-btn ${
                  state.value_study.terminator_enabled ? "is-active" : ""
                }`}
                aria-pressed={state.value_study.terminator_enabled}
                onClick={onToggleTerminator}
              >
                <IconTerminator size={13} />
                <span>Term</span>
              </button>
              <button
                type="button"
                className={`hud-btn ${state.value_study.squint_enabled ? "is-active" : ""}`}
                aria-pressed={state.value_study.squint_enabled}
                onClick={onToggleSquint}
              >
                <IconSquint size={13} />
                <span>Squint</span>
              </button>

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
                title="Toggle Perspective / Orthographic"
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
            title="Flip Horizontal"
            onClick={onToggleFlipH}
          >
            <IconFlipH size={13} />
          </button>

          <button
            type="button"
            className={`hud-btn ${state.camera.locked ? "is-active" : ""}`}
            aria-pressed={state.camera.locked}
            title="Lock Camera"
            onClick={onToggleCameraLock}
          >
            {state.camera.locked ? <IconLock size={13} /> : <IconUnlock size={13} />}
          </button>

          <button
            type="button"
            className={`hud-btn ${eyedropperActive ? "is-active" : ""}`}
            aria-pressed={eyedropperActive}
            title="Pixel Value Eyedropper"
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
            title="Reset Camera View Only"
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
