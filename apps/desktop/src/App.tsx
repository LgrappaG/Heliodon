import React, { useCallback, useEffect, useRef, useState } from "react";
import { InspectorPanel, type InspectorTab } from "./components/InspectorPanel";
import { SettingsModal } from "./components/SettingsModal";
import { ViewportCanvas } from "./components/ViewportCanvas";
import {
  arcballRotateLightDir,
  directSphereLightDir,
  dirToSpherical,
  drawAnalyticalFallback,
  effectiveOrbitRadius,
  pickPixelFromCanvas,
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
  copyPngToClipboard,
  deletePreset,
  deleteUserModel,
  exportPngBytes,
  exportPresetsBundleJson,
  importHdriBytes,
  importMeshBytes,
  isTauriRuntime,
  listPresets,
  listUserModels,
  loadPreset,
  nativeGizmoPointerDown,
  nativeGizmoPointerEnter,
  nativeGizmoPointerLeave,
  nativeGizmoPointerMove,
  nativeGizmoPointerUp,
  nativeGizmoProjectedPoints,
  nativeGizmoScrollIntensity,
  nativeGizmoTickFade,
  parseImportedPresetsJson,
  pollSessionSync,
  renderNativePreviewRgba8,
  savePresetAtomic,
  selectAssetNative,
  setRenderQuality,
  setWindowAlwaysOnTop,
  setWindowCompactMode,
  setWindowOpacity as setNativeWindowOpacity,
  startWindowDrag,
  startWindowResizeSE,
  trimIdleMemory,
  writeSessionSync,
} from "./lib/tauriBridge";
import {
  createDefaultState,
  normalizeLegacyState,
  updateLightById,
  type GizmoHoverInfo,
  type HeliodonState,
  type LightEntry,
  type LightKind,
  type MaterialPreset,
  type MeshOptimizationReport,
  type PickedPixel,
  type PresetFile,
  type ProjectedGizmoPoint,
  type ThemeMode,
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
  cap: RenderResolutionCap
): { targetW: number; targetH: number; dpr: number } {
  const safeW = Math.max(64, cssW || 640);
  const safeH = Math.max(64, cssH || 480);
  const rawDpr = window.devicePixelRatio || 1;
  const maxDpr = cap >= 4096 ? 2 : 1.5;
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

export const App: React.FC = () => {
  const [state, setState] = useState<HeliodonState>(() => createDefaultState());
  const [settings, setSettings] = useState<AppSettings>(() => createDefaultSettings());
  const [activeTab, setActiveTab] = useState<InspectorTab>("lighting");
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
  const [undoCounts, setUndoCounts] = useState<{ undo: number; redo: number }>({
    undo: 0,
    redo: 0,
  });

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const dirtyRef = useRef<boolean>(true);
  const stateRef = useRef<HeliodonState>(state);
  const settingsRef = useRef<AppSettings>(settings);
  const windowOpacityRef = useRef<number>(windowOpacity);
  const selectedLightIdRef = useRef<string>(selectedLightId);
  const compactModeRef = useRef<boolean>(compactMode);
  const pinnedOnTopRef = useRef<boolean>(pinnedOnTop);

  const inFlightRef = useRef<boolean>(false);
  const rafScheduledRef = useRef<boolean>(false);
  const fadeAnimatingRef = useRef<boolean>(false);
  const lastFadeTsRef = useRef<number>(0);
  const toastTimerRef = useRef<number | null>(null);
  const idleTrimTimerRef = useRef<number | null>(null);
  const idleTrimmedRef = useRef<boolean>(false);

  const undoStackRef = useRef<HeliodonState[]>([]);
  const redoStackRef = useRef<HeliodonState[]>([]);
  const gestureActiveRef = useRef<boolean>(false);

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
    void nativeGizmoProjectedPoints(st, w, h)
      .then((pts) => {
        if (pts) {
          projectedPointsRef.current = pts;
        }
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
              fadeAnimatingRef.current = stillAnimating;
              dirtyRef.current = true;
              scheduleRender();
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
      const { targetW, targetH, dpr } = computeRenderDimensions(
        rect.width,
        rect.height,
        settingsRef.current.renderResolutionCap
      );
      const snapshot = stateRef.current;
      dirtyRef.current = false;

      if (isTauriRuntime()) {
        inFlightRef.current = true;
        void renderNativePreviewRgba8(snapshot, targetW, targetH, dpr)
          .then((frame) => {
            if (!frame) {
              return;
            }
            const ctx = canvas.getContext("2d", { willReadFrequently: true });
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
            if (canvas.width !== targetW || canvas.height !== targetH) {
              canvas.width = targetW;
              canvas.height = targetH;
            }
            drawAnalyticalFallback(canvas, snapshot, fallbackGizmoRef.current);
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
        if (canvas.width !== targetW || canvas.height !== targetH) {
          canvas.width = targetW;
          canvas.height = targetH;
        }
        drawAnalyticalFallback(canvas, snapshot, fallbackGizmoRef.current);
      }
    });
  }, [cancelIdleTrim, refreshProjectedPoints, scheduleIdleTrim]);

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
        void setRenderQuality(!loaded.lowMemoryMode)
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
    if (!state.sync_meta.live_sync_enabled) {
      return;
    }
    void writeSessionSync(state).catch(() => {});
  }, [state]);

  useEffect(() => {
    if (!state.sync_meta.live_sync_enabled) {
      return;
    }
    const timer = window.setInterval(() => {
      void pollSessionSync()
        .then((remote) => {
          if (remote && remote.sync_meta.revision > stateRef.current.sync_meta.revision) {
            stateRef.current = remote;
            setState(remote);
            dirtyRef.current = true;
            scheduleRender();
          }
        })
        .catch(() => {});
    }, 1500);
    return () => window.clearInterval(timer);
  }, [state.sync_meta.live_sync_enabled, scheduleRender]);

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

  const handleCopyPngClipboard = useCallback(() => {
    void copyPngToClipboard(stateRef.current, canvasRef.current, true)
      .then((bytes) => {
        showToast(`Copied transparent PNG (${Math.max(1, Math.round(bytes / 1024))} KB)`);
      })
      .catch((err: unknown) => {
        showToast(err instanceof Error ? err.message : "PNG clipboard copy failed");
      });
  }, [showToast]);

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
    const c = canvasRef.current;
    if (c) {
      c.toBlob((blob) => {
        if (blob) {
          saveBlob(blob);
          showToast("Exported Transparent PNG");
        }
      }, "image/png");
    }
  }, [showToast]);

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
      const sc = settingsRef.current.shortcuts;
      if (matchesShortcut(e, sc.openSettings)) {
        e.preventDefault();
        setSettingsOpen(true);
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
      if (!st.ui.gizmos_visible) return -1;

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

      const cx = viewW * 0.5;
      const cy = viewH * 0.5;
      const orbitR =
        Math.min(viewW, viewH) *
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
      setHoverInfo(null);
      return;
    }
    const l = st.lighting.lights[idx];
    const orbitR =
      Math.min(viewW, viewH) *
      0.32 *
      effectiveOrbitRadius(st.camera.distance, st.camera.focal_length_mm);
    const p = projectLightToGizmo(
      l,
      st.camera.yaw_deg,
      st.camera.pitch_deg,
      viewW * 0.5,
      viewH * 0.5,
      orbitR,
      st.camera.flip_h
    );
    setHoverInfo({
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
  }, []);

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
    setHoverInfo(null);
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
  }, [scheduleRender]);

  const handleViewportPointerDown = useCallback(
    (
      xLogical: number,
      yLogical: number,
      viewW: number,
      viewH: number,
      button: number,
      shiftHeld: boolean,
      altHeld: boolean,
      ctrlHeld: boolean
    ): "gizmo" | "camera" | "pan" | "locked" => {
      const st = stateRef.current;
      lastDragPtRef.current = { x: xLogical, y: yLogical };
      const hitIdx = hitTestGizmo(xLogical, yLogical, viewW, viewH);
      const selectedIdx = Math.max(
        0,
        Math.min(st.lighting.lights.length - 1, fallbackGizmoRef.current.selectedLightIdx)
      );

      if (button === 0 && ((ctrlHeld && altHeld) || altHeld || hitIdx >= 0)) {
        undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), st];
        redoStackRef.current = [];
        syncUndoCounts();
        gestureActiveRef.current = true;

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
              setHoverInfo(res.hoverInfo);
              if (res.stateJson) applyNativeGizmoJson(res.stateJson);
              if (res.animating) fadeAnimatingRef.current = true;
              if (res.changed) {
                dirtyRef.current = true;
                scheduleRender();
              }
            })
            .catch(() => {});
          return "gizmo";
        }

        const idx =
          ctrlHeld && altHeld ? selectedIdx : altHeld ? selectedIdx : Math.min(hitIdx, st.lighting.lights.length - 1);
        if (idx >= 0) {
          fallbackGizmoRef.current.selectedLightIdx = idx;
          fallbackGizmoRef.current.draggingLightIdx = idx;
          fallbackDragAltRef.current = altHeld && !ctrlHeld;
          const orbitR =
            Math.min(viewW, viewH) *
            0.32 *
            effectiveOrbitRadius(st.camera.distance, st.camera.focal_length_mm);
          const proj = projectLightToGizmo(
            st.lighting.lights[idx],
            st.camera.yaw_deg,
            st.camera.pitch_deg,
            viewW * 0.5,
            viewH * 0.5,
            orbitR,
            st.camera.flip_h
          );
          fallbackDragBackRef.current = proj.depth < 0;
          setSelectedLightId(st.lighting.lights[idx].id);
          if (ctrlHeld && altHeld) {
            const nx =
              ((xLogical - viewW * 0.5) / (Math.min(viewW, viewH) * 0.24)) *
              (st.camera.flip_h ? -1 : 1);
            const ny = -(yLogical - viewH * 0.5) / (Math.min(viewW, viewH) * 0.24);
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
          return "gizmo";
        }
      }

      if (button === 2) {
        if (hitIdx >= 0) {
          fallbackGizmoRef.current.selectedLightIdx = hitIdx;
          setSelectedLightId(st.lighting.lights[hitIdx].id);
          updateFallbackHoverInfo(viewW, viewH);
          return "gizmo";
        }
      }

      if (st.camera.locked) {
        return "locked";
      }
      undoStackRef.current = [...undoStackRef.current.slice(-(MAX_UNDO_STEPS - 1)), st];
      redoStackRef.current = [];
      syncUndoCounts();
      gestureActiveRef.current = true;
      return "camera";
    },
    [
      applyNativeGizmoJson,
      commitState,
      hitTestGizmo,
      scheduleRender,
      syncUndoCounts,
      updateFallbackHoverInfo,
    ]
  );

  const flushNativePointerMove = useCallback(() => {
    moveRafRef.current = null;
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
        setHoverInfo(res.hoverInfo);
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
  }, [applyNativeGizmoJson, scheduleRender]);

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
          const orbitR =
            Math.min(viewW, viewH) *
            0.32 *
            effectiveOrbitRadius(st.camera.distance, st.camera.focal_length_mm);
          const nextDir = directSphereLightDir(
            st.camera.yaw_deg,
            st.camera.pitch_deg,
            xLogical,
            yLogical,
            viewW * 0.5,
            viewH * 0.5,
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

  const handleViewportPointerUp = useCallback(() => {
    gestureActiveRef.current = false;
    fallbackGizmoRef.current.draggingLightIdx = -1;
    fallbackGizmoRef.current.scrollGaugeActive = false;
    fallbackDragAltRef.current = false;
    lastDragPtRef.current = null;
    pendingMoveRef.current = null;
    if (isTauriRuntime()) {
      const rect = canvasRef.current?.getBoundingClientRect();
      void nativeGizmoPointerUp(stateRef.current, rect?.width || 640, rect?.height || 480)
        .then((res) => {
          if (res) setHoverInfo(res.hoverInfo);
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
              if (res) setHoverInfo(res.hoverInfo);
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

      if (stateRef.current.camera.locked) return;
      commitState((s) => ({
        ...s,
        camera: {
          ...s.camera,
          distance: Math.max(1.5, Math.min(18, s.camera.distance - steps * 0.4)),
        },
      }));
    },
    [applyNativeGizmoJson, commitState, hitTestGizmo, updateFallbackHoverInfo]
  );

  const handlePickPixelAt = useCallback(
    (xLogical: number, yLogical: number, viewW: number, viewH: number, commit = false) => {
      const c = canvasRef.current;
      if (!c) return;
      const sx = Math.floor((xLogical / Math.max(1, viewW)) * c.width);
      const sy = Math.floor((yLogical / Math.max(1, viewH)) * c.height);
      if (commit) {
        setEyedropperActive(false);
      }
      const px = pickPixelFromCanvas(c, sx, sy);
      if (px) {
        setPickedPixel(px);
        if (commit) showToast(`Picked ${px.hex}`);
      }
    },
    [showToast]
  );

  const handleApplyClassic = (presetId: string) => {
    const spec = CLASSIC_KEY_RIG[presetId];
    if (!spec) return;
    commitState((s) => ({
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
    }));
  };

  const handleUpdateLight = (lightId: string, patch: Partial<LightEntry>) => {
    commitState((s) => updateLightById(s, lightId, patch));
  };

  const handleRemoveLight = (lightId: string) => {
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
  };

  const handleSelectMaterial = (preset: MaterialPreset) => {
    const defaults = MATERIAL_DEFAULTS[preset];
    commitState((s) => ({
      ...s,
      material: { ...s.material, preset, ...defaults },
    }));
  };

  const handleSelectAsset = (assetId: string) => {
    commitState((s) => ({
      ...s,
      asset: { ...s.asset, asset_id: assetId },
    }));
    if (isTauriRuntime()) {
      void selectAssetNative(assetId)
        .then(() => {
          dirtyRef.current = true;
          scheduleRender();
        })
        .catch(() => {});
    }
  };

  const handleImportMeshFile = (file: File) => {
    const curSettings = settingsRef.current;
    setImportingMesh(true);
    void importMeshBytes(file, curSettings.autoOptimizeModels, curSettings.maxModelTris)
      .then((res) => {
        setLastMeshReport(res.optimizationReport ?? null);
        commitState((s) => ({
          ...s,
          asset: { ...s.asset, asset_id: res.assetId },
        }));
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

  const handleDropFiles = (files: FileList) => {
    const file = files.item(0);
    if (!file) return;
    const lower = file.name.toLowerCase();
    if (lower.endsWith(".hdr")) {
      handleImportHdriFile(file);
    } else if (/\.(glb|gltf|obj|fbx)$/.test(lower)) {
      handleImportMeshFile(file);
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
            asset: { ...s.asset, asset_id: p.asset_id },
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
            asset: { ...stateRef.current.asset, asset_id: p.asset_id },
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

  const handleUpdateSettings = (patch: Partial<AppSettings>) => {
    const next = { ...settingsRef.current, ...patch };
    settingsRef.current = next;
    setSettings(next);
    void saveAppSettings(next);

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
    if (patch.lowMemoryMode !== undefined && isTauriRuntime()) {
      void setRenderQuality(!patch.lowMemoryMode)
        .then(() => {
          dirtyRef.current = true;
          scheduleRender();
        })
        .catch(() => {});
    }
    if (patch.renderResolutionCap !== undefined) {
      dirtyRef.current = true;
      scheduleRender();
    }
    if (patch.compactOpacity !== undefined) {
      setWindowOpacity(patch.compactOpacity);
      if (compactModeRef.current) {
        void setNativeWindowOpacity(patch.compactOpacity).catch(() => {});
      }
    }
  };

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
        canUndo={undoCounts.undo > 0}
        canRedo={undoCounts.redo > 0}
        hoverInfo={hoverInfo}
        onViewportPointerEnter={handleViewportEnter}
        onViewportPointerLeave={handleViewportLeave}
        onViewportPointerMove={handleViewportPointerMove}
        onViewportPointerDown={handleViewportPointerDown}
        onViewportPointerUp={handleViewportPointerUp}
        onViewportWheel={handleViewportWheel}
        onOrbitCamera={(dxPx, dyPx) =>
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
          )
        }
        onPanCamera={(dx, dy) =>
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
          )
        }
        onSelectLight={setSelectedLightId}
        onUpdateLight={handleUpdateLight}
        onApplyClassic={handleApplyClassic}
        onToggleLightSolo={handleToggleLightSolo}
        onToggleLightMute={handleToggleLightMute}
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
        onSetMode={(mode) =>
          commitState((s) => ({ ...s, ui: { ...s.ui, mode } }))
        }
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
        onTogglePin={handleTogglePin}
        onToggleCompact={handleToggleCompact}
        onWindowOpacityChange={(op) => {
          setWindowOpacity(op);
          const next = { ...settingsRef.current, compactOpacity: op };
          setSettings(next);
          void saveAppSettings(next);
          void setNativeWindowOpacity(op).catch(() => {});
        }}
        onStartWindowDrag={() => {
          void startWindowDrag().catch(() => {});
        }}
        onStartWindowResizeSE={() => {
          void startWindowResizeSE().catch(() => {});
        }}
        onCopyPngClipboard={handleCopyPngClipboard}
        onExportPng={handleExportPng}
        onDropFiles={handleDropFiles}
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
          onTabChange={setActiveTab}
          onSelectLight={setSelectedLightId}
          onApplyClassic={handleApplyClassic}
          onUpdateLight={handleUpdateLight}
          onRemoveLight={handleRemoveLight}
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
  );
};

export default App;
