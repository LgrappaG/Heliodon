import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  isHandAsset,
  normalizeLegacyState,
  type CustomHandPoseSummary,
  type GizmoActionResult,
  type HandFingerIndex,
  type HandPoseState,
  type HandPresetId,
  type HeliodonState,
  type KeyAngleEstimate,
  type MeshOptimizationReport,
  type PresetFile,
  type ProjectedFingerCapsule,
  type ProjectedGizmoPoint,
  type RefLightAnalysis,
  type SourceApp,
  type ThumbIkDragResponse,
  type UserModelInfo,
} from "../types/heliodon";
import { dirToSpherical, getCameraBasis } from "./fallbackRenderer";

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
const LOCAL_HAND_POSES_KEY = "heliodon_custom_hand_poses_v1";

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
  maxTris = 45000,
  slotIdx = 0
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
      "x-slot-idx": String(slotIdx),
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

export async function loadSlotBuiltinAsset(
  slotIdx: number,
  assetId: string
): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("load_slot_builtin_asset", { slotIdx, assetId });
}

export async function loadSlotCustomModelPath(
  slotIdx: number,
  path: string,
  optimizeEnabled = true,
  maxTris = 45000
): Promise<ImportedMeshPayload | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const summary = await invoke<ImportedMeshSummaryDto>("load_slot_custom_model_path", {
    slotIdx,
    path,
    optimizeEnabled,
    maxTris,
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

export async function clearSlotNative(slotIdx: number): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("clear_slot", { slotIdx });
}

export async function pickSceneSlotNative(
  state: HeliodonState,
  xLogical: number,
  yLogical: number,
  viewW: number,
  viewH: number
): Promise<number> {
  if (!isTauriRuntime()) {
    return -1;
  }
  return invoke<number>("pick_scene_slot", {
    stateJson: JSON.stringify(state),
    xLogical,
    yLogical,
    viewW,
    viewH,
  });
}

export interface TransformDragResult {
  axis: number;
  changed: boolean;
  stateJson: string | null;
}

export async function transformDragBeginNative(
  state: HeliodonState,
  xLogical: number,
  yLogical: number,
  viewW: number,
  viewH: number
): Promise<TransformDragResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<TransformDragResult>("transform_drag_begin", {
    stateJson: JSON.stringify(state),
    xLogical,
    yLogical,
    viewW,
    viewH,
  });
}

export async function transformDragMoveNative(
  state: HeliodonState,
  xLogical: number,
  yLogical: number,
  viewW: number,
  viewH: number,
  shiftHeld: boolean
): Promise<TransformDragResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<TransformDragResult>("transform_drag_move", {
    stateJson: JSON.stringify(state),
    xLogical,
    yLogical,
    viewW,
    viewH,
    shiftHeld,
  });
}

export async function transformDragEndNative(
  state: HeliodonState
): Promise<TransformDragResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<TransformDragResult>("transform_drag_end", {
    stateJson: JSON.stringify(state),
  });
}

function readLocalCustomHandPoses(): CustomHandPoseSummary[] {
  if (typeof localStorage === "undefined") {
    return [];
  }
  try {
    const raw = localStorage.getItem(LOCAL_HAND_POSES_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed) ? (parsed as CustomHandPoseSummary[]) : [];
  } catch {
    return [];
  }
}

function writeLocalCustomHandPoses(items: CustomHandPoseSummary[]): void {
  if (typeof localStorage === "undefined") {
    return;
  }
  localStorage.setItem(LOCAL_HAND_POSES_KEY, JSON.stringify(items));
}

export async function saveCustomHandPose(
  name: string,
  pose: HandPoseState
): Promise<CustomHandPoseSummary> {
  const cleanName = name.trim().slice(0, 80);
  if (!cleanName) {
    throw new Error("Hand pose name cannot be empty");
  }
  if (!isTauriRuntime()) {
    const now = Date.now();
    const id =
      typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
        ? crypto.randomUUID()
        : `hand_pose_${now}`;
    const entry: CustomHandPoseSummary = {
      schema_version: 1,
      id,
      name: cleanName,
      created_at_ms: now,
      updated_at_ms: now,
      pose,
    };
    const next = [...readLocalCustomHandPoses(), entry].sort((a, b) =>
      a.name.localeCompare(b.name)
    );
    writeLocalCustomHandPoses(next);
    return entry;
  }
  return invoke<CustomHandPoseSummary>("save_custom_hand_pose", {
    name: cleanName,
    handPoseJson: JSON.stringify(pose),
  });
}

export async function listCustomHandPoses(): Promise<CustomHandPoseSummary[]> {
  if (!isTauriRuntime()) {
    return readLocalCustomHandPoses();
  }
  return invoke<CustomHandPoseSummary[]>("list_custom_hand_poses");
}

export async function deleteCustomHandPose(poseId: string): Promise<void> {
  if (!isTauriRuntime()) {
    writeLocalCustomHandPoses(
      readLocalCustomHandPoses().filter((p) => p.id !== poseId)
    );
    return;
  }
  await invoke<void>("delete_custom_hand_pose", { poseId });
}

export interface AtelierBridgeSyncPayload {
  stateJson: string;
  sourceApp: SourceApp;
  revision: number;
}

export async function setAtelierBridgeEnabled(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("set_atelier_bridge_enabled", { enabled });
}

export async function listenAtelierBridgeSync(
  handler: (state: HeliodonState, sourceApp: SourceApp) => void
): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  const unlisten = await listen<AtelierBridgeSyncPayload>(
    "atelier-bridge-sync",
    (event) => {
      const payload = event.payload;
      if (!payload || payload.sourceApp === "desktop_pc") {
        return;
      }
      try {
        const parsed = normalizeLegacyState(
          JSON.parse(payload.stateJson) as HeliodonState
        );
        handler(parsed, payload.sourceApp);
      } catch {
        // Ignore malformed bridge event
      }
    }
  );
  return unlisten;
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

export interface DecodedRefImage {
  width: number;
  height: number;
  rgba: Uint8ClampedArray;
  bitmapCanvas: HTMLCanvasElement;
}

export async function decodeImageFileToRgba8(
  file: File,
  maxDim = 2048
): Promise<DecodedRefImage> {
  if (file.size === 0 || file.size > MAX_PNG_FILE_BYTES) {
    throw new Error("Reference image must be 1 byte..=32 MiB.");
  }
  const lower = file.name.toLowerCase();
  const validExt = /\.(png|jpe?g|webp)$/.test(lower);
  const validMime =
    file.type === "image/png" || file.type === "image/jpeg" || file.type === "image/webp";
  if (!validExt && !validMime) {
    throw new Error("Supported reference formats: .png, .jpg, .jpeg, .webp");
  }

  let srcW = 0;
  let srcH = 0;
  let drawSource: CanvasImageSource;
  let closeBitmap: (() => void) | null = null;
  let revokeUrl: string | null = null;

  if (typeof createImageBitmap === "function") {
    let bitmap: ImageBitmap;
    try {
      bitmap = await createImageBitmap(file, { imageOrientation: "from-image" });
    } catch {
      bitmap = await createImageBitmap(file);
    }
    srcW = bitmap.width;
    srcH = bitmap.height;
    drawSource = bitmap;
    closeBitmap = () => bitmap.close();
  } else {
    const url = URL.createObjectURL(file);
    revokeUrl = url;
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error("Failed to decode reference image"));
      el.src = url;
    });
    srcW = img.naturalWidth || img.width;
    srcH = img.naturalHeight || img.height;
    drawSource = img;
  }

  try {
    const cap = Math.max(64, Math.min(2048, Math.round(maxDim)));
    const maxSrc = Math.max(srcW, srcH, 1);
    const scale = maxSrc > cap ? cap / maxSrc : 1.0;
    const outW = Math.max(1, Math.round(srcW * scale));
    const outH = Math.max(1, Math.round(srcH * scale));

    const bitmapCanvas = document.createElement("canvas");
    bitmapCanvas.width = outW;
    bitmapCanvas.height = outH;
    const bCtx = bitmapCanvas.getContext("2d");
    if (!bCtx) {
      throw new Error("Canvas 2D context unavailable for reference image decode");
    }
    bCtx.drawImage(drawSource, 0, 0, outW, outH);

    let rgba: Uint8ClampedArray;
    if (typeof OffscreenCanvas !== "undefined") {
      const off = new OffscreenCanvas(outW, outH);
      const oCtx = off.getContext("2d");
      if (oCtx) {
        oCtx.drawImage(bitmapCanvas, 0, 0);
        rgba = oCtx.getImageData(0, 0, outW, outH).data;
      } else {
        rgba = bCtx.getImageData(0, 0, outW, outH).data;
      }
    } else {
      rgba = bCtx.getImageData(0, 0, outW, outH).data;
    }

    return { width: outW, height: outH, rgba, bitmapCanvas };
  } finally {
    closeBitmap?.();
    if (revokeUrl) URL.revokeObjectURL(revokeUrl);
  }
}

export async function loadRefPhotoRgba8(
  rgba: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number
): Promise<{ width: number; height: number }> {
  if (!isTauriRuntime()) {
    return { width, height };
  }
  const exactBytes = new Uint8Array(rgba.byteLength);
  exactBytes.set(rgba);
  return invoke<{ width: number; height: number }>("load_ref_photo_rgba8", exactBytes, {
    headers: {
      "x-ref-width": String(width),
      "x-ref-height": String(height),
    },
  });
}

export async function clearRefPhoto(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("clear_ref_photo");
}

function srgbByteToLinear(u8: number): number {
  const c = u8 / 255;
  return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
}

function linearToOklab(r: number, g: number, b: number): [number, number, number] {
  const l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b;
  const m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b;
  const s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b;
  const l_ = Math.cbrt(Math.max(0, l));
  const m_ = Math.cbrt(Math.max(0, m));
  const s_ = Math.cbrt(Math.max(0, s));
  return [
    0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
    1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
    0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
  ];
}

function oklabToLinearRgb(lab: [number, number, number]): [number, number, number] {
  const l_ = lab[0] + 0.3963377774 * lab[1] + 0.2158037573 * lab[2];
  const m_ = lab[0] - 0.1055613458 * lab[1] - 0.0638541728 * lab[2];
  const s_ = lab[0] - 0.0894841775 * lab[1] - 1.2914855480 * lab[2];
  const l = l_ * l_ * l_;
  const m = m_ * m_ * m_;
  const s = s_ * s_ * s_;
  return [
    Math.max(0, 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
    Math.max(0, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    Math.max(0, -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s),
  ];
}

function linearToSrgbU8Triplet(rgb: [number, number, number]): [number, number, number] {
  const conv = (v: number) => {
    const c = Math.max(0, Math.min(1, v));
    const s = c <= 0.0031308 ? c * 12.92 : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;
    return Math.round(Math.max(0, Math.min(255, s * 255)));
  };
  return [conv(rgb[0]), conv(rgb[1]), conv(rgb[2])];
}

function estimateKelvinFromLinear(rgb: [number, number, number]): number {
  const [r, g, b] = rgb;
  const maxC = Math.max(r, g, b, 1e-6);
  const rn = r / maxC;
  const gn = g / maxC;
  const bn = b / maxC;
  const x = 0.4124 * rn + 0.3576 * gn + 0.1805 * bn;
  const y = 0.2126 * rn + 0.7152 * gn + 0.0722 * bn;
  const z = 0.0193 * rn + 0.1192 * gn + 0.9505 * bn;
  const sum = Math.max(x + y + z, 1e-6);
  const cx = x / sum;
  const cy = y / sum;
  const n = (cx - 0.3320) / Math.max(1e-4, Math.abs(0.1858 - cy)) * Math.sign(0.1858 - cy || 1);
  const cct = 449 * n * n * n + 3525 * n * n + 6823.3 * n + 5520.33;
  return Math.round(Math.max(1800, Math.min(12000, Number.isFinite(cct) ? cct : 5500)));
}

export function analyzeRefPhotoRgba8Fallback(
  rgba: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number
): RefLightAnalysis {
  if (width <= 0 || height <= 0 || rgba.length < width * height * 4) {
    throw new Error("Invalid reference photo buffer for analysis");
  }
  const maxSide = Math.max(width, height);
  const step = Math.max(1, Math.floor(maxSide / 256));
  const oklabAll: Array<[number, number, number]> = [];
  const oklabFiltered: Array<[number, number, number]> = [];

  for (let y = 0; y < height; y += step) {
    for (let x = 0; x < width; x += step) {
      const idx = (y * width + x) * 4;
      if (rgba[idx + 3] < 128) continue;
      const lab = linearToOklab(
        srgbByteToLinear(rgba[idx]),
        srgbByteToLinear(rgba[idx + 1]),
        srgbByteToLinear(rgba[idx + 2])
      );
      oklabAll.push(lab);
      const chroma = Math.hypot(lab[1], lab[2]);
      const isWhitePaper = lab[0] > 0.92 && chroma < 0.045;
      const isBlackLineart = lab[0] < 0.14 && chroma < 0.045;
      if (!isWhitePaper && !isBlackLineart) {
        oklabFiltered.push(lab);
      }
    }
  }

  if (oklabAll.length === 0) {
    throw new Error("Reference photo contains no opaque pixels");
  }

  const filteredCount = oklabFiltered.length;
  const allCount = oklabAll.length;
  const pixels = filteredCount >= 4 ? oklabFiltered : oklabAll;
  pixels.sort((a, b) => a[0] - b[0]);

  const n = pixels.length;
  const p10 = pixels[Math.floor((n * 10) / 100)][0];
  const medianL = pixels[Math.floor(n / 2)][0];
  const p90 = pixels[Math.min(n - 1, Math.floor((n * 90) / 100))][0];
  const spread = Math.max(0, p90 - p10);

  if (filteredCount < 4 || spread < 0.03) {
    return {
      key_color_srgb: [230, 230, 230],
      key_kelvin: 5500,
      key_intensity: 2.2,
      fill_color_srgb: [128, 128, 128],
      fill_kelvin: 5500,
      fill_intensity: 0.45,
      ambient_color_srgb: [64, 64, 64],
      ambient_intensity: 0.35,
      notan_threshold_bias: 0.0,
      confidence: Math.max(0, Math.min(0.15, spread * 4)),
    };
  }

  const avgSlice = (start: number, end: number): [number, number, number] => {
    const s = Math.max(0, Math.min(n - 1, start));
    const e = Math.max(s + 1, Math.min(n, end));
    let l = 0;
    let a = 0;
    let b = 0;
    for (let i = s; i < e; i++) {
      l += pixels[i][0];
      a += pixels[i][1];
      b += pixels[i][2];
    }
    const inv = 1 / (e - s);
    return [l * inv, a * inv, b * inv];
  };

  const q1 = Math.max(1, Math.floor(n / 4));
  const f0 = Math.min(n - 1, Math.floor(n / 6));
  const f1 = Math.min(n, Math.max(f0 + 1, Math.floor(n / 2)));
  const q3 = Math.min(n - 1, Math.floor((3 * n) / 4));

  const ambientLab = avgSlice(0, q1);
  const fillLab = avgSlice(f0, f1);
  const keyLab = avgSlice(q3, n);

  const keyLin = oklabToLinearRgb(keyLab);
  const fillLin = oklabToLinearRgb(fillLab);
  const ambientLin = oklabToLinearRgb(ambientLab);

  const contrastRatio = Math.max(0.05, Math.min(0.95, keyLab[0] - ambientLab[0]));
  const keyIntensity = Math.max(0.8, Math.min(5.0, 1.6 + contrastRatio * 2.2));
  const fillIntensity = Math.max(0.05, Math.min(2.0, 0.15 + fillLab[0] * 0.95));
  const ambientIntensity = Math.max(0.05, Math.min(1.5, 0.12 + ambientLab[0] * 0.7));
  const notanBias = Math.max(-0.35, Math.min(0.35, 0.52 - medianL));
  const coverage = Math.max(0, Math.min(1, filteredCount / Math.max(1, allCount)));
  const confidence = Math.max(
    0.2,
    Math.min(1.0, Math.max(0, Math.min(1, spread / 0.45)) * (0.4 + 0.6 * coverage))
  );

  return {
    key_color_srgb: linearToSrgbU8Triplet(keyLin),
    key_kelvin: estimateKelvinFromLinear(keyLin),
    key_intensity: keyIntensity,
    fill_color_srgb: linearToSrgbU8Triplet(fillLin),
    fill_kelvin: estimateKelvinFromLinear(fillLin),
    fill_intensity: fillIntensity,
    ambient_color_srgb: linearToSrgbU8Triplet(ambientLin),
    ambient_intensity: ambientIntensity,
    notan_threshold_bias: notanBias,
    confidence,
  };
}

export async function analyzeRefPhotoLighting(
  fallbackImage?: { rgba: Uint8ClampedArray; width: number; height: number } | null
): Promise<RefLightAnalysis> {
  if (isTauriRuntime()) {
    return invoke<RefLightAnalysis>("analyze_ref_photo_lighting");
  }
  if (!fallbackImage) {
    throw new Error("No reference photo loaded");
  }
  return analyzeRefPhotoRgba8Fallback(
    fallbackImage.rgba,
    fallbackImage.width,
    fallbackImage.height
  );
}

export function estimateKeyFromPinsFallback(
  state: HeliodonState,
  highlightU: number,
  highlightV: number,
  shadowU: number,
  shadowV: number,
  isRim: boolean
): KeyAngleEstimate {
  const valid =
    Number.isFinite(highlightU) &&
    Number.isFinite(highlightV) &&
    Number.isFinite(shadowU) &&
    Number.isFinite(shadowV) &&
    Number.isFinite(state.camera.yaw_deg) &&
    Number.isFinite(state.camera.pitch_deg);

  const rawDx = highlightU - shadowU;
  const dx = state.camera.flip_h ? -rawDx : rawDx;
  const dy = -(highlightV - shadowV);
  const len = Math.hypot(dx, dy);

  let nx: number;
  let ny: number;
  let nz: number;
  if (!valid || len < 1e-4) {
    nx = 0.45;
    ny = 0.45;
    const fz = Math.sqrt(1.0 - nx * nx - ny * ny);
    nz = isRim ? -fz : fz;
  } else {
    const r = Math.max(0.05, Math.min(0.92, len * 2.2));
    nx = (dx / len) * r;
    ny = (dy / len) * r;
    const nzAbs = Math.sqrt(Math.max(0, 1.0 - r * r));
    nz = isRim ? -nzAbs : nzAbs;
  }

  const { right, up, camDir } = getCameraBasis(state.camera.yaw_deg, state.camera.pitch_deg);
  const worldDir = {
    x: right.x * nx + up.x * ny + camDir.x * nz,
    y: right.y * nx + up.y * ny + camDir.y * nz,
    z: right.z * nx + up.z * ny + camDir.z * nz,
  };
  return dirToSpherical(worldDir, 0);
}

export async function estimateKeyFromRefPins(
  state: HeliodonState,
  highlightU: number,
  highlightV: number,
  shadowU: number,
  shadowV: number,
  isRim: boolean
): Promise<KeyAngleEstimate> {
  if (!isTauriRuntime()) {
    return estimateKeyFromPinsFallback(state, highlightU, highlightV, shadowU, shadowV, isRim);
  }
  return invoke<KeyAngleEstimate>("estimate_key_from_ref_pins", {
    stateJson: JSON.stringify(state),
    highlightU,
    highlightV,
    shadowU,
    shadowV,
    isRim,
  });
}
