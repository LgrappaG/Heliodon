import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  isHandAsset,
  normalizeLegacyState,
  type GizmoActionResult,
  type HandFingerIndex,
  type HandPresetId,
  type HeliodonState,
  type MeshOptimizationReport,
  type PresetFile,
  type ProjectedFingerCapsule,
  type ProjectedGizmoPoint,
  type ThumbIkDragResponse,
  type UserModelInfo,
} from "../types/heliodon";

export interface ImportedMeshPayload {
  assetId: string;
  vertexCount: number;
  indexCount: number;
  verticesBytes: Uint8Array;
  indicesBytes: Uint8Array;
  optimizationReport?: MeshOptimizationReport | null;
}

const LOCAL_PRESETS_KEY = "heliodon_presets_v1";
const LOCAL_SYNC_KEY = "heliodon_session_sync_v1";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export interface NativeFrameResult {
  width: number;
  height: number;
  rgba: Uint8ClampedArray<ArrayBuffer>;
}

export async function renderNativePreviewRgba8(
  state: HeliodonState,
  width: number,
  height: number,
  dpr = 1
): Promise<NativeFrameResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const buf = await invoke<ArrayBuffer>("render_native_preview_rgba8", {
    stateJson: JSON.stringify(state),
    width,
    height,
    dpr,
  });
  if (buf.byteLength < 8) {
    throw new Error("Truncated native preview frame (< 8 bytes)");
  }
  const view = new DataView(buf);
  const frameW = view.getUint32(0, true);
  const frameH = view.getUint32(4, true);
  const expectedBytes = frameW * frameH * 4;
  if (frameW === 0 || frameH === 0 || buf.byteLength !== 8 + expectedBytes) {
    throw new Error(
      `Native preview frame size mismatch: ${frameW}x${frameH} (${buf.byteLength} bytes)`
    );
  }
  return {
    width: frameW,
    height: frameH,
    rgba: new Uint8ClampedArray(buf, 8, expectedBytes),
  };
}

export async function setRenderQuality(
  msaaEnabled: boolean,
  shadowMapSize?: number
): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("set_render_quality", { msaaEnabled, shadowMapSize });
}

export async function trimIdleMemory(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("trim_idle_memory");
}

export async function selectAssetNative(assetId: string): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("select_asset", { assetId });
}

export async function exportPngBytes(
  state: HeliodonState,
  width = 1024,
  height = 1024,
  transparentBg = true
): Promise<Uint8Array | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const buf = await invoke<ArrayBuffer>("export_png_bytes", {
    stateJson: JSON.stringify(state),
    width,
    height,
    transparentBg,
  });
  return new Uint8Array(buf);
}

export async function copyPngToClipboard(
  state: HeliodonState,
  canvasEl: HTMLCanvasElement | null,
  transparentBg = true
): Promise<number> {
  if (isTauriRuntime()) {
    return invoke<number>("copy_png_to_clipboard", {
      stateJson: JSON.stringify(state),
      width: Math.max(512, canvasEl?.width || 1024),
      height: Math.max(512, canvasEl?.height || 1024),
      transparentBg,
    });
  }
  if (!canvasEl) {
    throw new Error("Canvas unavailable for PNG copy");
  }
  const blob = await new Promise<Blob | null>((resolve) => canvasEl.toBlob(resolve, "image/png"));
  if (!blob) {
    throw new Error("PNG export failed");
  }
  if (typeof navigator !== "undefined" && navigator.clipboard && "write" in navigator.clipboard) {
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
  }
  return blob.size;
}

export async function setWindowAlwaysOnTop(onTop: boolean): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("set_always_on_top", { onTop });
}

export async function setWindowCompactMode(compact: boolean): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("set_compact_mode", { compact });
}

export async function setWindowOpacity(opacity: number): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("set_window_opacity", { opacity });
}

export async function startWindowDrag(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("start_window_drag");
}

export async function startWindowResizeSE(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await getCurrentWindow().startResizeDragging("SouthEast");
}

export async function nativeGizmoPointerMove(
  state: HeliodonState,
  xLogical: number,
  yLogical: number,
  viewW: number,
  viewH: number,
  shiftHeld: boolean,
  altHeld: boolean,
  ctrlHeld: boolean
): Promise<GizmoActionResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<GizmoActionResult>("native_gizmo_pointer_move", {
    stateJson: JSON.stringify(state),
    xLogical,
    yLogical,
    viewW,
    viewH,
    shiftHeld,
    altHeld,
    ctrlHeld,
  });
}

export async function nativeGizmoPointerDown(
  state: HeliodonState,
  xLogical: number,
  yLogical: number,
  viewW: number,
  viewH: number,
  button: number,
  shiftHeld: boolean,
  altHeld: boolean,
  ctrlHeld: boolean,
  selectedLightIdx?: number
): Promise<GizmoActionResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<GizmoActionResult>("native_gizmo_pointer_down", {
    stateJson: JSON.stringify(state),
    xLogical,
    yLogical,
    viewW,
    viewH,
    button,
    shiftHeld,
    altHeld,
    ctrlHeld,
    selectedLightIdx: selectedLightIdx ?? null,
  });
}

export async function nativeGizmoPointerEnter(
  state: HeliodonState,
  viewW: number,
  viewH: number
): Promise<GizmoActionResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<GizmoActionResult>("native_gizmo_pointer_enter", {
    stateJson: JSON.stringify(state),
    viewW,
    viewH,
  });
}

export interface ViewportOverlaysPayload {
  gizmoPoints: ProjectedGizmoPoint[];
  handFingers: ProjectedFingerCapsule[];
}

export async function nativeViewportOverlays(
  state: HeliodonState,
  viewW: number,
  viewH: number,
  includeHand: boolean
): Promise<ViewportOverlaysPayload | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<ViewportOverlaysPayload>("native_viewport_overlays", {
    stateJson: JSON.stringify(state),
    viewW,
    viewH,
    includeHand,
  });
}

export async function nativeGizmoProjectedPoints(
  state: HeliodonState,
  viewW: number,
  viewH: number
): Promise<ProjectedGizmoPoint[] | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<ProjectedGizmoPoint[]>("native_gizmo_projected_points", {
    stateJson: JSON.stringify(state),
    viewW,
    viewH,
  });
}

export async function nativeGizmoPointerUp(
  state: HeliodonState,
  viewW: number,
  viewH: number
): Promise<GizmoActionResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<GizmoActionResult>("native_gizmo_pointer_up", {
    stateJson: JSON.stringify(state),
    viewW,
    viewH,
  });
}

export async function nativeGizmoPointerLeave(
  state: HeliodonState,
  viewW: number,
  viewH: number
): Promise<GizmoActionResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<GizmoActionResult>("native_gizmo_pointer_leave", {
    stateJson: JSON.stringify(state),
    viewW,
    viewH,
  });
}

export async function nativeGizmoScrollIntensity(
  state: HeliodonState,
  deltaSteps: number,
  viewW: number,
  viewH: number
): Promise<GizmoActionResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<GizmoActionResult>("native_gizmo_scroll_intensity", {
    stateJson: JSON.stringify(state),
    deltaSteps,
    viewW,
    viewH,
  });
}

export async function nativeGizmoPlaceHighlight(
  state: HeliodonState,
  xLogical: number,
  yLogical: number,
  viewW: number,
  viewH: number
): Promise<GizmoActionResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<GizmoActionResult>("native_gizmo_place_highlight", {
    stateJson: JSON.stringify(state),
    xLogical,
    yLogical,
    viewW,
    viewH,
  });
}

export async function nativeGizmoTickFade(
  state: HeliodonState,
  dtMs: number
): Promise<boolean> {
  if (!isTauriRuntime()) {
    return false;
  }
  return invoke<boolean>("native_gizmo_tick_fade", {
    stateJson: JSON.stringify(state),
    dtMs,
  });
}

export async function importMeshFromPath(
  path: string,
  optimizeEnabled = true,
  maxTris = 45000
): Promise<ImportedMeshPayload | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const raw = await invoke<ArrayBuffer>("import_mesh_binary", {
    path,
    optimizeEnabled,
    maxTris,
  });
  const payload = decodeMeshFrame(raw);
  payload.optimizationReport = await invoke<MeshOptimizationReport | null>("get_last_mesh_report");
  return payload;
}

interface ImportedMeshSummaryDto {
  assetId: string;
  vertexCount: number;
  indexCount: number;
  optimizationReport?: MeshOptimizationReport | null;
}

export async function importMeshBytes(
  file: File,
  optimizeEnabled = true,
  maxTris = 45000
): Promise<ImportedMeshPayload> {
  const stem =
    file.name.replace(/\.[^.]+$/, "").replace(/[^A-Za-z0-9_-]/g, "_") || "custom_mesh";
  if (!isTauriRuntime()) {
    return {
      assetId: stem.slice(0, 64),
      vertexCount: 0,
      indexCount: 0,
      verticesBytes: new Uint8Array(),
      indicesBytes: new Uint8Array(),
    };
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  const summary = await invoke<ImportedMeshSummaryDto>("import_mesh_bytes", bytes, {
    headers: {
      "x-file-name": encodeURIComponent(file.name),
      "x-optimize-enabled": String(optimizeEnabled),
      "x-max-tris": String(maxTris),
    },
  });
  return {
    assetId: summary.assetId,
    vertexCount: summary.vertexCount,
    indexCount: summary.indexCount,
    verticesBytes: new Uint8Array(),
    indicesBytes: new Uint8Array(),
    optimizationReport: summary.optimizationReport ?? null,
  };
}

export async function listUserModels(): Promise<UserModelInfo[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return invoke<UserModelInfo[]>("list_user_models");
}

export async function deleteUserModel(assetId: string): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("delete_user_model", { assetId });
}

export async function loadSettingsJson(): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<string | null>("load_settings_json");
}

export async function saveSettingsJson(settingsJson: string): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("save_settings_json", { settingsJson });
}

export async function importHdriBytes(file: File): Promise<string> {
  if (!file.name.toLowerCase().endsWith(".hdr")) {
    throw new Error("Only Radiance .hdr files are supported.");
  }
  if (!isTauriRuntime()) {
    return file.name;
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  return invoke<string>("import_hdri_bytes", bytes, {
    headers: {
      "x-file-name": encodeURIComponent(file.name),
    },
  });
}

const MAX_PNG_FILE_BYTES = 32 * 1024 * 1024;

export async function importGoboPngBytes(file: File): Promise<string> {
  if (!file.name.toLowerCase().endsWith(".png")) {
    throw new Error("Only .png Gobo cookies are supported.");
  }
  if (file.size === 0 || file.size > MAX_PNG_FILE_BYTES) {
    throw new Error("Gobo PNG must be 1 byte..=32 MiB.");
  }
  const stem =
    file.name.replace(/\.[^.]+$/, "").replace(/[^A-Za-z0-9_-]/g, "_") || "custom";
  if (!isTauriRuntime()) {
    return `custom_gobo_${stem}`.slice(0, 64);
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  return invoke<string>("import_gobo_png_bytes", bytes, {
    headers: {
      "x-file-name": encodeURIComponent(file.name),
    },
  });
}

export async function clearGoboPng(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("clear_gobo_png");
}

export async function importMatcapPngBytes(file: File): Promise<string> {
  if (!file.name.toLowerCase().endsWith(".png")) {
    throw new Error("Only .png MatCap spheres are supported.");
  }
  if (file.size === 0 || file.size > MAX_PNG_FILE_BYTES) {
    throw new Error("MatCap PNG must be 1 byte..=32 MiB.");
  }
  const stem =
    file.name.replace(/\.[^.]+$/, "").replace(/[^A-Za-z0-9_-]/g, "_") || "custom";
  if (!isTauriRuntime()) {
    return `custom_matcap_${stem}`.slice(0, 64);
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  return invoke<string>("import_matcap_png_bytes", bytes, {
    headers: {
      "x-file-name": encodeURIComponent(file.name),
    },
  });
}

export async function clearMatcapPng(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("clear_matcap_png");
}

export async function exportContactSheetPngBytes(
  state: HeliodonState,
  tileWidth = 512,
  tileHeight = 512,
  transparentBg = true
): Promise<Uint8Array | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const buf = await invoke<ArrayBuffer>("export_contact_sheet_png_bytes", {
    stateJson: JSON.stringify(state),
    tileWidth,
    tileHeight,
    transparentBg,
  });
  return new Uint8Array(buf);
}

export async function copyContactSheetToClipboard(
  state: HeliodonState,
  canvasEl: HTMLCanvasElement | null,
  tileWidth = 512,
  tileHeight = 512,
  transparentBg = true
): Promise<number> {
  if (isTauriRuntime()) {
    return invoke<number>("copy_contact_sheet_to_clipboard", {
      stateJson: JSON.stringify(state),
      tileWidth,
      tileHeight,
      transparentBg,
    });
  }
  if (!canvasEl) {
    throw new Error("Canvas unavailable for Contact Sheet copy");
  }
  const blob = await new Promise<Blob | null>((resolve) => canvasEl.toBlob(resolve, "image/png"));
  if (!blob) {
    throw new Error("PNG export failed");
  }
  if (typeof navigator !== "undefined" && navigator.clipboard && "write" in navigator.clipboard) {
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
  }
  return blob.size;
}

const PNG_SIG = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

function parsePngItxtFallback(bytes: Uint8Array): HeliodonState | null {
  if (bytes.length < 8) return null;
  for (let i = 0; i < 8; i++) {
    if (bytes[i] !== PNG_SIG[i]) return null;
  }
  const dec = new TextDecoder("utf-8", { fatal: false });
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let pos = 8;
  while (pos + 12 <= bytes.length) {
    const len = dv.getUint32(pos, false);
    const type = String.fromCharCode(
      bytes[pos + 4],
      bytes[pos + 5],
      bytes[pos + 6],
      bytes[pos + 7]
    );
    const dataStart = pos + 8;
    const dataEnd = dataStart + len;
    if (dataEnd + 4 > bytes.length) return null;
    if (type === "iTXt") {
      const chunk = bytes.subarray(dataStart, dataEnd);
      const kwNul = chunk.indexOf(0);
      if (kwNul > 0 && dec.decode(chunk.subarray(0, kwNul)) === "heliodon_state_v2") {
        if (kwNul + 5 <= chunk.length && chunk[kwNul + 1] === 0 && chunk[kwNul + 2] === 0) {
          let p = kwNul + 3;
          const langNul = chunk.indexOf(0, p);
          if (langNul < 0) return null;
          p = langNul + 1;
          const transNul = chunk.indexOf(0, p);
          if (transNul < 0) return null;
          const jsonStr = dec.decode(chunk.subarray(transNul + 1));
          const parsed = JSON.parse(jsonStr) as HeliodonState;
          return normalizeLegacyState(parsed);
        }
      }
    }
    if (type === "IEND") break;
    pos = dataEnd + 4;
  }
  return null;
}

export async function parsePngStateBytes(bytes: Uint8Array): Promise<HeliodonState | null> {
  if (!isTauriRuntime()) {
    try {
      return parsePngItxtFallback(bytes);
    } catch {
      return null;
    }
  }
  const json = await invoke<string | null>("parse_png_state_bytes", bytes);
  return json ? normalizeLegacyState(JSON.parse(json) as HeliodonState) : null;
}

export async function loadAssetBinary(assetId: string): Promise<ImportedMeshPayload | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const raw = await invoke<ArrayBuffer>("load_asset_binary", { assetId });
  return decodeMeshFrame(raw);
}

export function decodeMeshFrame(raw: ArrayBuffer): ImportedMeshPayload {
  if (raw.byteLength < 12) {
    throw new Error("Truncated mesh IPC frame (< 12 bytes)");
  }
  const view = new DataView(raw);
  const idLen = view.getUint32(0, true);
  const vertexBytesLen = view.getUint32(4, true);
  const indexBytesLen = view.getUint32(8, true);
  if (vertexBytesLen % 80 !== 0 || indexBytesLen % 4 !== 0) {
    throw new Error("Misaligned vertex/index payload in mesh IPC frame");
  }
  const totalExpected = 12 + idLen + vertexBytesLen + indexBytesLen;
  if (totalExpected !== raw.byteLength) {
    throw new Error(
      `Mesh IPC frame size mismatch: expected ${totalExpected}, got ${raw.byteLength}`
    );
  }
  const bytes = new Uint8Array(raw);
  const idStart = 12;
  const vStart = idStart + idLen;
  const iStart = vStart + vertexBytesLen;
  const assetId = new TextDecoder().decode(bytes.subarray(idStart, vStart));
  return {
    assetId,
    vertexCount: vertexBytesLen / 80,
    indexCount: indexBytesLen / 4,
    verticesBytes: bytes.subarray(vStart, iStart),
    indicesBytes: bytes.subarray(iStart, iStart + indexBytesLen),
  };
}

function readLocalPresets(): PresetFile[] {
  if (typeof localStorage === "undefined") {
    return [];
  }
  try {
    const raw = localStorage.getItem(LOCAL_PRESETS_KEY);
    if (!raw) {
      return [];
    }
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed) ? (parsed as PresetFile[]) : [];
  } catch {
    return [];
  }
}

function writeLocalPresets(items: PresetFile[]): void {
  if (typeof localStorage === "undefined") {
    return;
  }
  localStorage.setItem(LOCAL_PRESETS_KEY, JSON.stringify(items));
}

export async function listPresets(): Promise<PresetFile[]> {
  if (!isTauriRuntime()) {
    return readLocalPresets();
  }
  const json = await invoke<string>("list_presets");
  return JSON.parse(json) as PresetFile[];
}

export async function savePresetAtomic(
  name: string,
  category: PresetFile["category"],
  state: HeliodonState
): Promise<string> {
  if (!isTauriRuntime()) {
    const id =
      typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
        ? crypto.randomUUID()
        : `preset-${Date.now()}`;
    const now = Date.now();
    const entry: PresetFile = {
      schema_version: 1,
      id,
      name: name.trim().slice(0, 64) || "Untitled Study",
      category,
      builtin: false,
      created_at_ms: now,
      updated_at_ms: now,
      source_app: "desktop_pc",
      asset_id: state.asset.asset_id,
      lighting: state.lighting,
      material: state.material,
      camera: state.camera,
      value_study: state.value_study,
      hand_pose: isHandAsset(state.asset.asset_id) ? state.asset.hand_pose : undefined,
    };
    const next = [...readLocalPresets().filter((p) => p.id !== id), entry];
    writeLocalPresets(next);
    return id;
  }
  return invoke<string>("save_preset_atomic", {
    name,
    category,
    stateJson: JSON.stringify(state),
  });
}

export async function loadPreset(presetId: string): Promise<PresetFile | null> {
  if (!isTauriRuntime()) {
    return readLocalPresets().find((p) => p.id === presetId) ?? null;
  }
  const json = await invoke<string>("load_preset", { presetId });
  return JSON.parse(json) as PresetFile;
}

export async function deletePreset(presetId: string): Promise<void> {
  if (!isTauriRuntime()) {
    writeLocalPresets(readLocalPresets().filter((p) => p.id !== presetId));
    return;
  }
  await invoke<void>("delete_preset", { presetId });
}

export function exportPresetsBundleJson(presets: PresetFile[]): string {
  return JSON.stringify(
    {
      schema_version: 1,
      bundle_type: "heliodon_preset_bundle",
      exported_at_ms: Date.now(),
      presets,
    },
    null,
    2
  );
}

export function parseImportedPresetsJson(raw: string): PresetFile[] {
  const parsed = JSON.parse(raw) as unknown;
  if (
    parsed &&
    typeof parsed === "object" &&
    "presets" in parsed &&
    Array.isArray((parsed as { presets: unknown[] }).presets)
  ) {
    return (parsed as { presets: PresetFile[] }).presets;
  }
  if (parsed && typeof parsed === "object" && "lighting" in parsed && "material" in parsed) {
    return [parsed as PresetFile];
  }
  throw new Error("Invalid Heliodon preset or bundle JSON");
}

export async function pollSessionSync(): Promise<HeliodonState | null> {
  if (!isTauriRuntime()) {
    if (typeof localStorage === "undefined") {
      return null;
    }
    const raw = localStorage.getItem(LOCAL_SYNC_KEY);
    return raw ? normalizeLegacyState(JSON.parse(raw) as HeliodonState) : null;
  }
  const json = await invoke<string | null>("poll_session_sync");
  return json ? normalizeLegacyState(JSON.parse(json) as HeliodonState) : null;
}

export async function writeSessionSync(state: HeliodonState): Promise<HeliodonState> {
  if (!isTauriRuntime()) {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(LOCAL_SYNC_KEY, JSON.stringify(state));
    }
    return state;
  }
  const json = await invoke<string>("write_session_sync", {
    stateJson: JSON.stringify(state),
  });
  return normalizeLegacyState(JSON.parse(json) as HeliodonState);
}

export async function setHandPoseParam(
  state: HeliodonState,
  param: string,
  value: number,
  finger: HandFingerIndex | null = null
): Promise<HeliodonState | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const json = await invoke<string>("set_hand_pose_param", {
    stateJson: JSON.stringify(state),
    param,
    value,
    finger,
  });
  return normalizeLegacyState(JSON.parse(json) as HeliodonState);
}

export async function applyHandPreset(
  state: HeliodonState,
  presetId: HandPresetId
): Promise<HeliodonState | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const json = await invoke<string>("apply_hand_preset", {
    stateJson: JSON.stringify(state),
    presetId,
  });
  return normalizeLegacyState(JSON.parse(json) as HeliodonState);
}

export async function resetHandPose(state: HeliodonState): Promise<HeliodonState | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const json = await invoke<string>("reset_hand_pose", {
    stateJson: JSON.stringify(state),
  });
  return normalizeLegacyState(JSON.parse(json) as HeliodonState);
}

export async function nativeHandProjectedBones(
  state: HeliodonState,
  viewW: number,
  viewH: number
): Promise<ProjectedFingerCapsule[] | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<ProjectedFingerCapsule[]>("native_hand_projected_bones", {
    stateJson: JSON.stringify(state),
    viewW,
    viewH,
  });
}

export async function solveThumbIkDrag(
  state: HeliodonState,
  cursorX: number,
  cursorY: number,
  viewW: number,
  viewH: number,
  shiftHeld: boolean,
  depthOffset: number,
  anchorDepth: number | null
): Promise<ThumbIkDragResponse | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<ThumbIkDragResponse | null>("solve_thumb_ik_drag", {
    stateJson: JSON.stringify(state),
    cursorX,
    cursorY,
    viewW,
    viewH,
    shiftHeld,
    depthOffset,
    anchorDepth,
  });
}
