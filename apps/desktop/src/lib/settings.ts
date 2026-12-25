import { loadSettingsJson, saveSettingsJson } from "./tauriBridge";
import type { ThemeMode, UiMode } from "../types/heliodon";

export type ShortcutAction =
  | "toggleGizmos"
  | "toggleCompactLight"
  | "resetCamera"
  | "toggleCompact"
  | "togglePin"
  | "flipH"
  | "toggleEyedropper"
  | "soloLight"
  | "valueCycle"
  | "toggleSquint"
  | "toggleTerminator"
  | "togglePlanar"
  | "toggleCameraLock"
  | "toggleOrtho"
  | "abCompare"
  | "copyPng"
  | "undo"
  | "redo"
  | "openSettings"
  | "slot1"
  | "slot2"
  | "slot3"
  | "transformMove"
  | "transformRotate"
  | "transformScale";

export interface ShortcutMeta {
  action: ShortcutAction;
  label: string;
  defaultKey: string;
}

export const SHORTCUT_META: ShortcutMeta[] = [
  { action: "toggleGizmos", label: "Toggle Light Gizmos", defaultKey: "G" },
  { action: "toggleCompactLight", label: "Compact Light Drawer", defaultKey: "K" },
  { action: "resetCamera", label: "Reset Camera", defaultKey: "R" },
  { action: "toggleCompact", label: "Toggle Compact Mode", defaultKey: "Ctrl+Shift+M" },
  { action: "togglePin", label: "Pin Window on Top", defaultKey: "Ctrl+Shift+P" },
  { action: "flipH", label: "Flip Horizontal", defaultKey: "M" },
  { action: "toggleEyedropper", label: "Eyedropper Probe", defaultKey: "I" },
  { action: "soloLight", label: "Solo Selected Light", defaultKey: "S" },
  { action: "valueCycle", label: "Cycle Value / Notan (Shift: 3T)", defaultKey: "V" },
  { action: "toggleSquint", label: "Toggle Squint Blur", defaultKey: "Q" },
  { action: "toggleTerminator", label: "Toggle Terminator", defaultKey: "T" },
  { action: "togglePlanar", label: "Toggle Planar Shading", defaultKey: "P" },
  { action: "toggleCameraLock", label: "Toggle Camera Lock", defaultKey: "L" },
  { action: "toggleOrtho", label: "Toggle Persp / Ortho", defaultKey: "O" },
  { action: "abCompare", label: "A/B Compare (Shift: Save A)", defaultKey: "\\" },
  { action: "copyPng", label: "Copy PNG to Clipboard", defaultKey: "Ctrl+C" },
  { action: "undo", label: "Undo", defaultKey: "Ctrl+Z" },
  { action: "redo", label: "Redo", defaultKey: "Ctrl+Y" },
  { action: "openSettings", label: "Open Settings", defaultKey: "Ctrl+," },
  { action: "slot1", label: "Camera Slot 1 (Shift to Save)", defaultKey: "1" },
  { action: "slot2", label: "Camera Slot 2 (Shift to Save)", defaultKey: "2" },
  { action: "slot3", label: "Camera Slot 3 (Shift to Save)", defaultKey: "3" },
  { action: "transformMove", label: "Transform: Move Slot", defaultKey: "W" },
  { action: "transformRotate", label: "Transform: Rotate Slot", defaultKey: "E" },
  { action: "transformScale", label: "Transform: Scale Slot", defaultKey: "X" },
];

export type ShortcutMap = Record<ShortcutAction, string>;

export type RenderResolutionCap = 1280 | 1600 | 1920 | 4096;
export type QualityPreset = "high_quality" | "high_performance";

export interface AppSettings {
  theme: ThemeMode;
  defaultMode: UiMode;
  gizmosAlwaysVisible: boolean;
  compactOpacity: number;
  liveSyncEnabled: boolean;
  autoOptimizeModels: boolean;
  maxModelTris: 20000 | 35000 | 45000 | 60000;
  qualityPreset: QualityPreset;
  renderResolutionCap: RenderResolutionCap;
  lowMemoryMode: boolean;
  invertOrbitX: boolean;
  onboardingDismissed?: boolean;
  shortcuts: ShortcutMap;
}

export function createDefaultShortcuts(): ShortcutMap {
  return {
    toggleGizmos: "G",
    toggleCompactLight: "K",
    resetCamera: "R",
    toggleCompact: "Ctrl+Shift+M",
    togglePin: "Ctrl+Shift+P",
    flipH: "M",
    toggleEyedropper: "I",
    soloLight: "S",
    valueCycle: "V",
    toggleSquint: "Q",
    toggleTerminator: "T",
    togglePlanar: "P",
    toggleCameraLock: "L",
    toggleOrtho: "O",
    abCompare: "\\",
    copyPng: "Ctrl+C",
    undo: "Ctrl+Z",
    redo: "Ctrl+Y",
    openSettings: "Ctrl+,",
    slot1: "1",
    slot2: "2",
    slot3: "3",
    transformMove: "W",
    transformRotate: "E",
    transformScale: "X",
  };
}

export function createDefaultSettings(): AppSettings {
  return {
    theme: "dark_studio",
    defaultMode: "simple",
    gizmosAlwaysVisible: true,
    compactOpacity: 1.0,
    liveSyncEnabled: false,
    autoOptimizeModels: true,
    maxModelTris: 45000,
    qualityPreset: "high_quality",
    renderResolutionCap: 1920,
    lowMemoryMode: false,
    invertOrbitX: false,
    onboardingDismissed: false,
    shortcuts: createDefaultShortcuts(),
  };
}

export function normalizeSettings(raw: Partial<AppSettings> | null | undefined): AppSettings {
  const def = createDefaultSettings();
  if (!raw || typeof raw !== "object") {
    return def;
  }
  const budget = raw.maxModelTris;
  const validBudget: 20000 | 35000 | 45000 | 60000 =
    budget === 20000 || budget === 35000 || budget === 45000 || budget === 60000
      ? budget
      : def.maxModelTris;
  const resCap = raw.renderResolutionCap;
  const validResCap: RenderResolutionCap =
    resCap === 1280 || resCap === 1600 || resCap === 1920 || resCap === 4096
      ? resCap
      : def.renderResolutionCap;
  const validQualityPreset: QualityPreset =
    raw.qualityPreset === "high_performance" || raw.qualityPreset === "high_quality"
      ? raw.qualityPreset
      : raw.lowMemoryMode === true
        ? "high_performance"
        : "high_quality";
  return {
    theme: raw.theme === "editorial_light" ? "editorial_light" : "dark_studio",
    defaultMode: raw.defaultMode === "advanced" ? "advanced" : "simple",
    gizmosAlwaysVisible:
      typeof raw.gizmosAlwaysVisible === "boolean" ? raw.gizmosAlwaysVisible : def.gizmosAlwaysVisible,
    compactOpacity:
      typeof raw.compactOpacity === "number" && Number.isFinite(raw.compactOpacity)
        ? Math.max(0.25, Math.min(1.0, raw.compactOpacity))
        : def.compactOpacity,
    liveSyncEnabled:
      typeof raw.liveSyncEnabled === "boolean" ? raw.liveSyncEnabled : def.liveSyncEnabled,
    autoOptimizeModels:
      typeof raw.autoOptimizeModels === "boolean" ? raw.autoOptimizeModels : def.autoOptimizeModels,
    maxModelTris: validBudget,
    qualityPreset: validQualityPreset,
    renderResolutionCap: validResCap,
    lowMemoryMode:
      typeof raw.lowMemoryMode === "boolean" ? raw.lowMemoryMode : def.lowMemoryMode,
    invertOrbitX:
      typeof raw.invertOrbitX === "boolean" ? raw.invertOrbitX : def.invertOrbitX,
    onboardingDismissed:
      typeof raw.onboardingDismissed === "boolean"
        ? raw.onboardingDismissed
        : def.onboardingDismissed,
    shortcuts: {
      ...def.shortcuts,
      ...(raw.shortcuts && typeof raw.shortcuts === "object" ? raw.shortcuts : {}),
    },
  };
}

const LOCAL_SETTINGS_KEY = "heliodon_settings_v2";

export async function loadAppSettings(): Promise<AppSettings> {
  try {
    const nativeRaw = await loadSettingsJson();
    if (nativeRaw) {
      return normalizeSettings(JSON.parse(nativeRaw) as Partial<AppSettings>);
    }
  } catch {
    // Fall back to browser storage
  }
  if (typeof localStorage !== "undefined") {
    try {
      const localRaw = localStorage.getItem(LOCAL_SETTINGS_KEY);
      if (localRaw) {
        return normalizeSettings(JSON.parse(localRaw) as Partial<AppSettings>);
      }
    } catch {
      // Ignore malformed storage
    }
  }
  return createDefaultSettings();
}

export async function saveAppSettings(settings: AppSettings): Promise<void> {
  const normalized = normalizeSettings(settings);
  const serialized = JSON.stringify(normalized, null, 2);
  if (typeof localStorage !== "undefined") {
    try {
      localStorage.setItem(LOCAL_SETTINGS_KEY, serialized);
    } catch {
      // Ignore storage quota errors
    }
  }
  try {
    await saveSettingsJson(serialized);
  } catch {
    // Browser preview fallback
  }
}

function normalizeMainKey(key: string): string {
  if (key === " ") return "Space";
  if (key.length === 1) return key.toUpperCase();
  return key;
}

export function formatShortcutFromEvent(e: KeyboardEvent): string | null {
  if (e.key === "Control" || e.key === "Shift" || e.key === "Alt" || e.key === "Meta") {
    return null;
  }
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("Ctrl");
  if (e.shiftKey) parts.push("Shift");
  if (e.altKey) parts.push("Alt");
  parts.push(normalizeMainKey(e.key));
  return parts.join("+");
}

export function matchesShortcut(e: KeyboardEvent, binding: string, allowShiftOnSingleKey = false): boolean {
  const clean = binding.trim();
  if (!clean) return false;
  const parts = clean.split("+").map((p) => p.trim());
  const wantCtrl = parts.includes("Ctrl");
  const wantShift = parts.includes("Shift");
  const wantAlt = parts.includes("Alt");
  const main = parts[parts.length - 1] ?? "";
  const actualCtrl = e.ctrlKey || e.metaKey;
  if (wantCtrl !== actualCtrl || wantAlt !== e.altKey) return false;
  if (!allowShiftOnSingleKey && wantShift !== e.shiftKey) return false;
  return normalizeMainKey(e.key).toUpperCase() === main.toUpperCase();
}

export function findShortcutConflict(
  shortcuts: ShortcutMap,
  targetAction: ShortcutAction,
  candidate: string
): ShortcutAction | null {
  const norm = candidate.trim().toUpperCase();
  if (!norm) return null;
  for (const [act, key] of Object.entries(shortcuts) as [ShortcutAction, string][]) {
    if (act !== targetAction && key.trim().toUpperCase() === norm) {
      return act;
    }
  }
  return null;
}
