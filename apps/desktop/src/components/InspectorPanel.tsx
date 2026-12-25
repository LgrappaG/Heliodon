import React, { useRef, useState } from "react";
import {
  hexToLinearRgb,
  kelvinToSrgbHex,
  linearRgbToHex,
} from "../lib/colorUtils";
import { complementaryBounceKelvin, middleTruncate } from "../lib/uiHelpers";
import {
  findHandHostSlot,
  isHandAsset,
  isPropAsset,
  PROP_MODELS,
  resolveSceneSlots,
  slotShortLabel,
  type CustomHandPoseSummary,
  type Euler3,
  type GoboMode,
  type HandFingerIndex,
  type HandPartSelection,
  type HandPoseState,
  type HandPresetId,
  type HandSocketKind,
  type HdriSource,
  type HeliodonState,
  type LightEntry,
  type LightKind,
  type MaterialPreset,
  type MeshOptimizationReport,
  type PresetFile,
  type SceneSlotState,
  type UserModelInfo,
  type ValueMode,
} from "../types/heliodon";
import { ColorSwatchInput } from "./ColorSwatchInput";
import {
  HandPoseSection,
  type HandRigSubTab,
  type HoldingPropOption,
} from "./HandPoseSection";
import {
  IconChevronDown,
  IconChevronRight,
  IconCopy,
  IconDownload,
  IconEye,
  IconEyeOff,
  IconHdri,
  IconPlus,
  IconTrash,
  IconUpload,
} from "./Icons";
import { ScrubSlider } from "./ScrubSlider";

export type InspectorTab = "lighting" | "assets" | "material" | "rig" | "presets";

export const BUILTIN_HEAD_MODELS = [
  { id: "model1", label: "Model 01 · Sculpted Head" },
  { id: "model2", label: "Model 02 · Planar Bust Detail" },
  { id: "model3", label: "Model 03 · Planar Bust Basic" },
  { id: "model4", label: "Model 04 · Portrait Bust" },
  { id: "model5", label: "Model 05 · Sculpted Head B" },
] as const;

export const BUILTIN_HAND_MODELS = [
  { id: "hand_right", label: "Articulated Hand" },
] as const;

export const PRIMITIVE_MODELS = [
  { id: "proc_sphere", label: "Sphere" },
  { id: "proc_box", label: "Cube" },
  { id: "proc_cylinder", label: "Cylinder" },
  { id: "proc_cone", label: "Cone" },
  { id: "proc_torus", label: "Torus" },
  { id: "proc_cluster", label: "Study Cluster" },
] as const;

export const BUILTIN_PROP_MODELS = PROP_MODELS;

export const CLASSIC_PRESETS = [
  { id: "classic_rembrandt", label: "Rembrandt", short: "Rem" },
  { id: "classic_loop", label: "Loop", short: "Loop" },
  { id: "classic_split", label: "Split", short: "Split" },
  { id: "classic_butterfly", label: "Butterfly", short: "Butt" },
  { id: "classic_rim_drama", label: "Rim Drama", short: "Rim" },
] as const;

const SIMPLE_MATERIALS: ReadonlyArray<{
  id: MaterialPreset;
  label: string;
  swatch: string;
}> = [
  { id: "matte_clay", label: "Matte Clay", swatch: "#9CA3AF" },
  { id: "skin_sss", label: "Skin SSS", swatch: "#D69E7E" },
  { id: "metallic", label: "Metallic", swatch: "#B8C2CE" },
  { id: "fresnel", label: "Fresnel", swatch: "#3A748A" },
  { id: "toon", label: "Toon", swatch: "#E2C379" },
  { id: "custom", label: "Custom", swatch: "#7C9885" },
];

const MATERIALS: ReadonlyArray<{
  id: MaterialPreset;
  label: string;
  swatch: string;
}> = [
  { id: "matte_clay", label: "Matte Clay", swatch: "#9CA3AF" },
  { id: "skin_sss", label: "Skin SSS", swatch: "#D69E7E" },
  { id: "metallic", label: "Metallic", swatch: "#B8C2CE" },
  { id: "fresnel", label: "Fresnel", swatch: "#3A748A" },
  { id: "toon", label: "Toon", swatch: "#E2C379" },
  { id: "hair", label: "Hair", swatch: "#6E5340" },
  { id: "cloth", label: "Cloth", swatch: "#6B8E9B" },
  { id: "ceramic", label: "Ceramic", swatch: "#DCE3E8" },
  { id: "matcap", label: "MatCap", swatch: "#C87D5C" },
  { id: "custom", label: "Custom", swatch: "#7C9885" },
];

const BUILTIN_GOBO_TILES: ReadonlyArray<{ id: Exclude<GoboMode, "off" | "custom">; label: string }> = [
  { id: "window", label: "Window" },
  { id: "blinds", label: "Blinds" },
  { id: "foliage", label: "Foliage" },
  { id: "arch", label: "Arch" },
];

const MATCAP_SPHERES: ReadonlyArray<{
  id: number;
  label: string;
  gradient: string;
}> = [
  {
    id: 0,
    label: "Plaster",
    gradient: "radial-gradient(circle at 34% 30%, #ECECE8 0%, #B8B5AF 45%, #555350 92%)",
  },
  {
    id: 1,
    label: "Terracotta",
    gradient: "radial-gradient(circle at 34% 30%, #E79B74 0%, #BA6444 48%, #52291E 92%)",
  },
  {
    id: 2,
    label: "Ceramic",
    gradient: "radial-gradient(circle at 32% 28%, #FFFFFF 0%, #A9BDC5 28%, #546A75 72%, #2B3942 96%)",
  },
  {
    id: 3,
    label: "Bronze",
    gradient: "radial-gradient(circle at 36% 28%, #F4C892 0%, #B17946 42%, #472B17 90%)",
  },
];

const HDRIS: ReadonlyArray<{ id: HdriSource; label: string }> = [
  { id: "softbox_dome", label: "Softbox Dome" },
  { id: "north_light", label: "North Light" },
  { id: "warm_rim", label: "Warm Rim" },
  { id: "golden_sky", label: "Golden Sky" },
];

const SIMPLE_VALUE_MODES: ReadonlyArray<{ id: ValueMode; label: string }> = [
  { id: "off", label: "Color" },
  { id: "oklab", label: "OKLab" },
  { id: "notan_2t", label: "2-Tone" },
  { id: "notan_3t", label: "3-Tone" },
];

const CLAY_SWATCHES = ["#C4B9AD", "#D8C5B4", "#9FA3AB", "#B88B72", "#DFDFDA"] as const;
const LENSES: ReadonlyArray<24 | 35 | 50 | 85 | 135> = [24, 35, 50, 85, 135];
const LIGHT_KINDS: ReadonlyArray<LightKind> = ["key", "fill", "rim", "area", "point"];

const FOLDER_TABS: ReadonlyArray<{ id: InspectorTab; label: string }> = [
  { id: "lighting", label: "Light" },
  { id: "assets", label: "Models" },
  { id: "material", label: "Clay" },
  { id: "rig", label: "Rig" },
  { id: "presets", label: "Presets" },
];

interface InspectorPanelProps {
  activeTab: InspectorTab;
  state: HeliodonState;
  selectedLightId: string;
  presets: PresetFile[];
  userModels: UserModelInfo[];
  importingMesh: boolean;
  lastMeshReport: MeshOptimizationReport | null;
  customHdriName: string | null;
  selectedHandPart: HandPartSelection;
  handRigSubTab: HandRigSubTab;
  customHandPoses: CustomHandPoseSummary[];
  onTabChange: (tab: InspectorTab) => void;
  onHandRigSubTabChange: (tab: HandRigSubTab) => void;
  onSelectHandPart: (part: HandPartSelection) => void;
  onSetHandParam: (param: string, value: number, finger?: HandFingerIndex | null) => void;
  onApplyHandPreset: (presetId: HandPresetId) => void;
  onResetHandPose: () => void;
  onHandGestureStart: () => void;
  onHandGestureEnd: () => void;
  onSelectHoldingProp: (propId: HoldingPropOption) => void;
  onSaveCustomHandPose: (name: string) => void;
  onApplyCustomHandPose: (pose: HandPoseState, name: string) => void;
  onDeleteCustomHandPose: (poseId: string) => void;
  onSelectSlot: (slotIdx: number) => void;
  onClearSlot: (slotIdx: number) => void;
  onUpdateSlotTransform: (
    patch: Partial<Pick<SceneSlotState, "position" | "rotation_deg" | "scale">>,
    pushUndo?: boolean
  ) => void;
  onResetSlotTransform: () => void;
  onSetSlotSocket: (socket: HandSocketKind) => void;
  onToggleAtelierBridge: (enabled: boolean) => void;
  onSelectLight: (lightId: string) => void;
  onApplyClassic: (presetId: string) => void;
  onUpdateLight: (lightId: string, patch: Partial<LightEntry>) => void;
  onToggleLightSolo: (lightIdx: number) => void;
  onRemoveLight: (lightId: string) => void;
  onSliderDragStart: () => void;
  onSliderDragEnd: () => void;
  onSelectMaterial: (preset: MaterialPreset) => void;
  onUpdateState: (updater: (prev: HeliodonState) => HeliodonState) => void;
  onSelectAsset: (assetId: string) => void;
  onDeleteUserModel: (assetId: string) => void;
  onImportMeshFile: (file: File) => void;
  onImportHdriFile: (file: File) => void;
  onSavePreset: (name: string) => void;
  onLoadPreset: (presetId: string) => void;
  onDeletePreset: (presetId: string) => void;
  onExportPresetsJson: () => void;
  onImportPresetsFile: (file: File) => void;
  onCopyPngClipboard: () => void;
  onExportPng: () => void;
  onCopyContactSheet: () => void;
  onExportContactSheet: () => void;
  onImportPngCardFile: (file: File) => void;
  onUploadGoboPng: (file: File) => void;
  onClearGoboPng: () => void;
  onUploadMatcapPng: (file: File) => void;
  onClearMatcapPng: () => void;
  onToggleWarmKeyCoolBounce: (enabled: boolean) => void;
  onSaveCameraSlot: (slotIdx: number) => void;
  onRecallCameraSlot: (slotIdx: number) => void;
}

function friendlyLightName(light: LightEntry, index: number): string {
  switch (light.kind) {
    case "key":
      return "Key Light";
    case "fill":
      return "Fill Bounce";
    case "rim":
      return "Rim Edge";
    case "area":
      return "Strip Area";
    default:
      return `Point ${index + 1}`;
  }
}

function renderGoboThumbSvg(mode: Exclude<GoboMode, "off" | "custom">) {
  if (mode === "window") {
    return (
      <svg viewBox="0 0 32 32" className="gobo-tile-thumb" aria-hidden="true">
        <rect width="32" height="32" fill="#181A1D" />
        <rect x="4" y="4" width="11" height="11" fill="#ECEEF0" />
        <rect x="17" y="4" width="11" height="11" fill="#ECEEF0" />
        <rect x="4" y="17" width="11" height="11" fill="#ECEEF0" />
        <rect x="17" y="17" width="11" height="11" fill="#ECEEF0" />
      </svg>
    );
  }
  if (mode === "blinds") {
    return (
      <svg viewBox="0 0 32 32" className="gobo-tile-thumb" aria-hidden="true">
        <rect width="32" height="32" fill="#181A1D" />
        <rect x="2" y="3" width="28" height="4" fill="#ECEEF0" />
        <rect x="2" y="10" width="28" height="4" fill="#ECEEF0" />
        <rect x="2" y="17" width="28" height="4" fill="#ECEEF0" />
        <rect x="2" y="24" width="28" height="4" fill="#ECEEF0" />
      </svg>
    );
  }
  if (mode === "foliage") {
    return (
      <svg viewBox="0 0 32 32" className="gobo-tile-thumb" aria-hidden="true">
        <rect width="32" height="32" fill="#181A1D" />
        <path
          d="M3 25 C10 19, 19 14, 29 7"
          stroke="#494E58"
          strokeWidth="1.4"
          fill="none"
          strokeLinecap="round"
        />
        <path d="M7 14 C10 10, 15 10, 16 14 C13 16, 9 16, 7 14 Z" fill="#ECEEF0" />
        <path d="M16 9 C19 5, 25 5, 26 9 C23 11, 18 11, 16 9 Z" fill="#ECEEF0" />
        <path d="M13 21 C17 17, 23 18, 23 22 C20 24, 15 24, 13 21 Z" fill="#ECEEF0" />
        <path d="M21 15 C24 12, 28 13, 28 16 C26 18, 23 18, 21 15 Z" fill="#ECEEF0" />
        <path d="M5 24 C7 21, 11 21, 11 25 C9 26, 6 26, 5 24 Z" fill="#ECEEF0" />
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 32 32" className="gobo-tile-thumb" aria-hidden="true">
      <rect width="32" height="32" fill="#181A1D" />
      <path d="M8 29V15a8 8 0 0 1 16 0v14H8Z" fill="#ECEEF0" />
    </svg>
  );
}

export function resolveLightDisplayHex(light: LightEntry): string {
  if (light.color_mode === "rgb") {
    return linearRgbToHex(light.tint_rgb);
  }
  return kelvinToSrgbHex(light.kelvin);
}

const InspectorPanelInner: React.FC<InspectorPanelProps> = ({
  activeTab,
  state,
  selectedLightId,
  presets,
  userModels,
  importingMesh,
  lastMeshReport,
  customHdriName,
  selectedHandPart,
  handRigSubTab,
  customHandPoses,
  onTabChange,
  onHandRigSubTabChange,
  onSelectHandPart,
  onSetHandParam,
  onApplyHandPreset,
  onResetHandPose,
  onHandGestureStart,
  onHandGestureEnd,
  onSelectHoldingProp,
  onSaveCustomHandPose,
  onApplyCustomHandPose,
  onDeleteCustomHandPose,
  onSelectSlot,
  onClearSlot,
  onUpdateSlotTransform,
  onResetSlotTransform,
  onSetSlotSocket,
  onToggleAtelierBridge,
  onSelectLight,
  onApplyClassic,
  onUpdateLight,
  onToggleLightSolo,
  onRemoveLight,
  onSliderDragStart,
  onSliderDragEnd,
  onSelectMaterial,
  onUpdateState,
  onSelectAsset,
  onDeleteUserModel,
  onImportMeshFile,
  onImportHdriFile,
  onSavePreset,
  onLoadPreset,
  onDeletePreset,
  onExportPresetsJson,
  onImportPresetsFile,
  onCopyPngClipboard,
  onExportPng,
  onCopyContactSheet,
  onExportContactSheet,
  onImportPngCardFile,
  onUploadGoboPng,
  onClearGoboPng,
  onUploadMatcapPng,
  onClearMatcapPng,
  onToggleWarmKeyCoolBounce,
  onSaveCameraSlot,
  onRecallCameraSlot,
}) => {
  const [presetName, setPresetName] = useState("Portrait Study");
  const [modelSearch, setModelSearch] = useState("");
  const [presetSearch, setPresetSearch] = useState("");
  const [materialAccordionOpen, setMaterialAccordionOpen] = useState(false);
  const [rigAccordionOpen, setRigAccordionOpen] = useState(false);
  const [confirmDeleteModelId, setConfirmDeleteModelId] = useState<string | null>(null);
  const [confirmDeletePresetId, setConfirmDeletePresetId] = useState<string | null>(null);

  const meshInputRef = useRef<HTMLInputElement | null>(null);
  const hdriInputRef = useRef<HTMLInputElement | null>(null);
  const presetInputRef = useRef<HTMLInputElement | null>(null);
  const goboInputRef = useRef<HTMLInputElement | null>(null);
  const matcapInputRef = useRef<HTMLInputElement | null>(null);
  const pngCardInputRef = useRef<HTMLInputElement | null>(null);

  const isSimple = state.ui.mode === "simple";
  const slots = resolveSceneSlots(state);
  const activeSlotIdx = Math.max(0, Math.min(3, state.active_slot ?? 0));
  const activeSlot = slots[activeSlotIdx] ?? slots[0];
  const enabledSlotCount = slots.filter((s) => s.enabled && s.asset_id).length;
  const handHostSlot = findHandHostSlot(state);
  const isHandActive = handHostSlot !== null || isHandAsset(state.asset.asset_id);
  const activePropSlot = slots.find(
    (s) =>
      s.enabled &&
      isPropAsset(s.asset_id) &&
      (s.attach_socket !== "none" || handHostSlot !== null)
  );
  const activePropId: HoldingPropOption =
    activePropSlot?.asset_id === "prop_pen" ||
    activePropSlot?.asset_id === "prop_sphere" ||
    activePropSlot?.asset_id === "prop_cup"
      ? activePropSlot.asset_id
      : "none";
  const totalModelsCount =
    BUILTIN_HEAD_MODELS.length +
    BUILTIN_HAND_MODELS.length +
    PRIMITIVE_MODELS.length +
    BUILTIN_PROP_MODELS.length +
    userModels.length;
  const modelNeedle = modelSearch.trim().toLowerCase();
  const matchesModelSearch = (label: string) =>
    !modelNeedle || label.toLowerCase().includes(modelNeedle);
  const activeSlotAssetId = activeSlot.enabled ? activeSlot.asset_id : "";
  const isMatcap = state.material.preset === "matcap";
  const keyLight = state.lighting.lights[0];
  const bounceKelvin = complementaryBounceKelvin(keyLight?.kelvin ?? 5200);
  const selectedLight =
    state.lighting.lights.find((l) => l.id === selectedLightId) ?? keyLight;
  const atCap = state.lighting.lights.length >= 4;

  const updateHeadPose = (patch: Partial<Euler3>) =>
    onUpdateState((s) => ({
      ...s,
      asset: {
        ...s.asset,
        rig_pose_deg: {
          ...s.asset.rig_pose_deg,
          head: { ...s.asset.rig_pose_deg.head, ...patch },
        },
      },
    }));

  const updateTurntable = (patch: Partial<Euler3>) =>
    onUpdateState((s) => ({
      ...s,
      asset: {
        ...s.asset,
        turntable_deg: { ...s.asset.turntable_deg, ...patch },
      },
    }));

  const switchLightColorMode = (light: LightEntry, mode: "kelvin" | "rgb") => {
    if (mode === "rgb") {
      const isNeutralTint =
        Math.abs(light.tint_rgb[0] - 1) < 1e-3 &&
        Math.abs(light.tint_rgb[1] - 1) < 1e-3 &&
        Math.abs(light.tint_rgb[2] - 1) < 1e-3;
      const seeded = isNeutralTint
        ? hexToLinearRgb(kelvinToSrgbHex(light.kelvin))
        : light.tint_rgb;
      onUpdateLight(light.id, { color_mode: "rgb", tint_rgb: seeded });
    } else {
      onUpdateLight(light.id, { color_mode: "kelvin", tint_rgb: [1, 1, 1] });
    }
  };

  const renderLightColorControls = (light: LightEntry) => {
    const colorMode = light.color_mode ?? "kelvin";
    const swatchHex = resolveLightDisplayHex(light);
    return (
      <div className="light-color-block">
        <div className="section-row-between">
          <span className="control-label">Light Color</span>
          <div className="seg-group" role="group" aria-label="Light Color Mode">
            <button
              type="button"
              className={`seg-btn ${colorMode === "kelvin" ? "is-active" : ""}`}
              onClick={() => switchLightColorMode(light, "kelvin")}
            >
              Kelvin
            </button>
            <button
              type="button"
              className={`seg-btn ${colorMode === "rgb" ? "is-active" : ""}`}
              onClick={() => switchLightColorMode(light, "rgb")}
            >
              RGB
            </button>
          </div>
        </div>

        <div className="row-inline">
          <ColorSwatchInput
            value={swatchHex}
            ariaLabel="Light Color Swatch"
            onDragStart={onSliderDragStart}
            onDragEnd={onSliderDragEnd}
            onChange={(hex) =>
              onUpdateLight(light.id, {
                color_mode: "rgb",
                tint_rgb: hexToLinearRgb(hex),
              })
            }
          />
          {colorMode === "kelvin" ? (
            <span className="helper-tag tnum">{Math.round(light.kelvin)}K</span>
          ) : (
            <button
              type="button"
              className="btn-secondary btn-xs"
              onClick={() => switchLightColorMode(light, "kelvin")}
            >
              Use Kelvin
            </button>
          )}
        </div>

        {colorMode === "kelvin" && (
          <ScrubSlider
            label="Temperature"
            value={light.kelvin}
            min={1800}
            max={12000}
            step={50}
            defaultValue={5600}
            unit="K"
            highlight
            onDragStart={onSliderDragStart}
            onDragEnd={onSliderDragEnd}
            onChange={(v) =>
              onUpdateLight(light.id, {
                color_mode: "kelvin",
                kelvin: Math.round(v),
                tint_rgb: [1, 1, 1],
              })
            }
          />
        )}
      </div>
    );
  };

  return (
    <aside className="inspector-panel" aria-label="Studio Inspector">
      <input
        ref={meshInputRef}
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
        ref={hdriInputRef}
        type="file"
        accept=".hdr"
        className="sr-only"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) onImportHdriFile(f);
          e.target.value = "";
        }}
      />
      <input
        ref={presetInputRef}
        type="file"
        accept=".json"
        className="sr-only"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) onImportPresetsFile(f);
          e.target.value = "";
        }}
      />
      <input
        ref={goboInputRef}
        type="file"
        accept=".png"
        className="sr-only"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) onUploadGoboPng(f);
          e.target.value = "";
        }}
      />
      <input
        ref={matcapInputRef}
        type="file"
        accept=".png"
        className="sr-only"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) onUploadMatcapPng(f);
          e.target.value = "";
        }}
      />
      <input
        ref={pngCardInputRef}
        type="file"
        accept=".png"
        className="sr-only"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) onImportPngCardFile(f);
          e.target.value = "";
        }}
      />

      {isSimple ? (
        <>
          <div className="inspector-simple-head">
            <h1 className="inspector-heading">Studio</h1>
            <button
              type="button"
              className="btn-secondary btn-xs"
              onClick={() =>
                onUpdateState((s) => ({ ...s, ui: { ...s.ui, mode: "advanced" } }))
              }
            >
              Advanced
            </button>
          </div>

          <div className="inspector-scroll">
            <section className="inspector-section">
              <div className="section-row-between">
                <h2 className="section-label">Subject</h2>
                <button
                  type="button"
                  className="btn-secondary btn-xs"
                  disabled={importingMesh}
                  onClick={() => meshInputRef.current?.click()}
                >
                  <IconUpload size={12} />
                  <span>{importingMesh ? "Optimizing..." : "Import"}</span>
                </button>
              </div>
              <div className="row-inline">
                <select
                  aria-label="Study Model"
                  className="studio-select"
                  style={{ flex: 1, minWidth: 0 }}
                  value={state.asset.asset_id}
                  onChange={(e) => onSelectAsset(e.target.value)}
                >
                  <optgroup label="Study Heads &amp; Busts">
                    {BUILTIN_HEAD_MODELS.map((m) => (
                      <option key={m.id} value={m.id}>
                        {m.label}
                      </option>
                    ))}
                  </optgroup>
                  <optgroup label="Hands &amp; Anatomy">
                    {BUILTIN_HAND_MODELS.map((m) => (
                      <option key={m.id} value={m.id}>
                        {m.label}
                      </option>
                    ))}
                  </optgroup>
                  <optgroup label="Geometric Primitives">
                    {PRIMITIVE_MODELS.map((m) => (
                      <option key={m.id} value={m.id}>
                        {m.label}
                      </option>
                    ))}
                  </optgroup>
                  {userModels.length > 0 && (
                    <optgroup label="Imported Models">
                      {userModels.map((m) => (
                        <option key={m.assetId} value={m.assetId}>
                          {middleTruncate(m.filename, 26)}
                        </option>
                      ))}
                    </optgroup>
                  )}
                </select>
                {userModels.some((m) => m.assetId === state.asset.asset_id) && (
                  <button
                    type="button"
                    className="mini-toggle"
                    title="Delete imported model"
                    aria-label="Delete imported model"
                    onClick={() => onDeleteUserModel(state.asset.asset_id)}
                  >
                    <IconTrash size={12} />
                  </button>
                )}
              </div>
              {lastMeshReport && (
                <div className="mesh-report-line tnum">
                  {lastMeshReport.was_decimated
                    ? `Optimized ${lastMeshReport.original_tris.toLocaleString()} -> ${lastMeshReport.final_tris.toLocaleString()} tris`
                    : `Loaded ${lastMeshReport.final_tris.toLocaleString()} tris`}
                </div>
              )}
            </section>

            {isHandActive && (
              <HandPoseSection
                variant="simple"
                handPose={state.asset.hand_pose}
                selectedPart={selectedHandPart}
                onSelectPart={onSelectHandPart}
                onSetParam={onSetHandParam}
                onApplyPreset={onApplyHandPreset}
                onResetPose={onResetHandPose}
                onGestureStart={onHandGestureStart}
                onGestureEnd={onHandGestureEnd}
              />
            )}

            {isMatcap && (
              <div className="matcap-passive-banner" role="note">
                MatCap uses baked lighting — scene lights &amp; terminator are paused. Switch Clay away from MatCap to relight.
              </div>
            )}

            <section className={`inspector-section ${isMatcap ? "is-matcap-disabled" : ""}`}>
              <h2 className="section-label">Lighting Presets</h2>
              <div className="option-grid">
                {CLASSIC_PRESETS.map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    className={`option-btn ${
                      state.lighting.active_preset_id === p.id ? "is-active" : ""
                    }`}
                    onClick={() => onApplyClassic(p.id)}
                  >
                    {p.label}
                  </button>
                ))}
              </div>
            </section>

            <section className={`inspector-section ${isMatcap ? "is-matcap-disabled" : ""}`}>
              <h2 className="section-label">Key Light</h2>
              {renderLightColorControls(keyLight)}
              <ScrubSlider
                label="Intensity"
                value={Math.round(keyLight.intensity * 50)}
                min={0}
                max={300}
                step={5}
                defaultValue={100}
                unit="%"
                onDragStart={onSliderDragStart}
                onDragEnd={onSliderDragEnd}
                onChange={(pct) =>
                  onUpdateLight(keyLight.id, { intensity: pct / 50 })
                }
              />
              <ScrubSlider
                label="Azimuth"
                value={keyLight.azimuth_deg}
                min={-180}
                max={180}
                step={1}
                defaultValue={35}
                unit="°"
                highlight
                onDragStart={onSliderDragStart}
                onDragEnd={onSliderDragEnd}
                onChange={(v) => onUpdateLight(keyLight.id, { azimuth_deg: v })}
              />
              <ScrubSlider
                label="Elevation"
                value={keyLight.elevation_deg}
                min={-90}
                max={90}
                step={1}
                defaultValue={28}
                unit="°"
                onDragStart={onSliderDragStart}
                onDragEnd={onSliderDragEnd}
                onChange={(v) => onUpdateLight(keyLight.id, { elevation_deg: v })}
              />
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={state.lighting.warm_key_cool_bounce_lock}
                  onChange={(e) => onToggleWarmKeyCoolBounce(e.target.checked)}
                />
                <span>
                  Warm Key ↔ Cool Bounce{" "}
                  <span className="helper-tag tnum">
                    ({Math.round(keyLight.kelvin)}K → {bounceKelvin}K)
                  </span>
                </span>
              </label>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={!state.ui.gizmos_auto_hide}
                  onChange={(e) =>
                    onUpdateState((s) => ({
                      ...s,
                      ui: { ...s.ui, gizmos_auto_hide: !e.target.checked },
                    }))
                  }
                />
                <span>Keep Gizmos Always Visible</span>
              </label>
            </section>

            <section className="inspector-section">
              <div className="section-row-between">
                <h2 className="section-label">Clay &amp; Value</h2>
                <button
                  type="button"
                  className={`mini-toggle ${state.material.planar_shading ? "is-active" : ""}`}
                  aria-pressed={state.material.planar_shading}
                  onClick={() =>
                    onUpdateState((s) => ({
                      ...s,
                      material: { ...s.material, planar_shading: !s.material.planar_shading },
                    }))
                  }
                >
                  Planar
                </button>
              </div>
              <div className="option-grid">
                {SIMPLE_MATERIALS.map((m) => (
                  <button
                    key={m.id}
                    type="button"
                    className={`option-btn has-swatch ${
                      state.material.preset === m.id ? "is-active" : ""
                    }`}
                    onClick={() => onSelectMaterial(m.id)}
                  >
                    <span
                      className="option-swatch"
                      style={{ backgroundColor: m.swatch }}
                      aria-hidden="true"
                    />
                    <span>{m.label}</span>
                  </button>
                ))}
              </div>
              <div className="row-inline">
                <ColorSwatchInput
                  value={state.material.albedo_srgb}
                  ariaLabel="Material Albedo Color"
                  onChange={(hex) =>
                    onUpdateState((s) => ({
                      ...s,
                      material: { ...s.material, preset: "custom", albedo_srgb: hex },
                    }))
                  }
                />
                {CLAY_SWATCHES.map((hex) => (
                  <button
                    key={hex}
                    type="button"
                    className={`swatch-btn ${
                      state.material.albedo_srgb.toUpperCase() === hex ? "is-active" : ""
                    }`}
                    style={{ backgroundColor: hex }}
                    aria-label={`Use swatch ${hex}`}
                    onClick={() =>
                      onUpdateState((s) => ({
                        ...s,
                        material: { ...s.material, albedo_srgb: hex },
                      }))
                    }
                  />
                ))}
              </div>
              <div className="seg-group full-width" role="group" aria-label="Quick Value Study">
                {SIMPLE_VALUE_MODES.map((vm) => (
                  <button
                    key={vm.id}
                    type="button"
                    className={`seg-btn ${
                      state.value_study.value_mode === vm.id ? "is-active" : ""
                    }`}
                    onClick={() =>
                      onUpdateState((s) => ({
                        ...s,
                        value_study: { ...s.value_study, value_mode: vm.id },
                      }))
                    }
                  >
                    {vm.label}
                  </button>
                ))}
              </div>
            </section>
          </div>
        </>
      ) : (
        <div className="folder-deck inspector-deck">
          <div className="folder-tablist inspector-tablist" role="tablist" aria-label="Studio Sections">
            {FOLDER_TABS.map((t) => (
              <button
                key={t.id}
                type="button"
                role="tab"
                aria-selected={activeTab === t.id}
                className="folder-tab"
                onClick={() => onTabChange(t.id)}
              >
                {t.label}
              </button>
            ))}
          </div>

          <div className="folder-body inspector-scroll">
            {activeTab === "lighting" && (
              <>
                {isMatcap && (
                  <div className="matcap-passive-banner" role="note">
                    MatCap uses baked lighting — scene lights &amp; terminator are paused. Switch Clay away from MatCap to relight.
                  </div>
                )}

                <section className={`inspector-section ${isMatcap ? "is-matcap-disabled" : ""}`}>
                  <div className="option-grid">
                    {CLASSIC_PRESETS.map((p) => (
                      <button
                        key={p.id}
                        type="button"
                        className={`option-btn ${
                          state.lighting.active_preset_id === p.id ? "is-active" : ""
                        }`}
                        onClick={() => onApplyClassic(p.id)}
                      >
                        {p.label}
                      </button>
                    ))}
                  </div>
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={state.lighting.warm_key_cool_bounce_lock}
                      onChange={(e) => onToggleWarmKeyCoolBounce(e.target.checked)}
                    />
                    <span>
                      Warm Key ↔ Cool Bounce{" "}
                      <span className="helper-tag tnum">
                        ({Math.round(keyLight.kelvin)}K → {bounceKelvin}K)
                      </span>
                    </span>
                  </label>

                  <div className="light-list" role="listbox" aria-label="Multi-Light Rig">
                    {state.lighting.lights.map((light, idx) => {
                      const selected = light.id === selectedLight.id;
                      const pct = Math.round(light.intensity * 50);
                      const orbColor = resolveLightDisplayHex(light);
                      return (
                        <div
                          key={light.id}
                          role="option"
                          aria-selected={selected}
                          tabIndex={0}
                          className={`light-row ${selected ? "is-selected" : ""} ${
                            light.muted ? "is-muted-row" : ""
                          }`}
                          onClick={() => onSelectLight(light.id)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter" || e.key === " ") {
                              e.preventDefault();
                              onSelectLight(light.id);
                            }
                          }}
                        >
                          <span
                            className="light-color-chip"
                            style={{ backgroundColor: orbColor }}
                            aria-hidden="true"
                          />
                          <span className="light-kind-tag">{light.kind.toUpperCase()}</span>
                          <span className="light-name">{friendlyLightName(light, idx)}</span>
                          <span className="light-pct tnum">{pct}%</span>
                          <div className="light-actions" onClick={(e) => e.stopPropagation()}>
                            <button
                              type="button"
                              className={`mini-toggle ${light.solo ? "is-active" : ""}`}
                              title="Solo this light"
                              onClick={() => onToggleLightSolo(idx)}
                            >
                              S
                            </button>
                            <button
                              type="button"
                              className={`mini-toggle ${light.muted ? "is-muted" : ""}`}
                              title={light.muted ? "Unmute light" : "Mute light"}
                              aria-label={light.muted ? "Unmute light" : "Mute light"}
                              onClick={() => onUpdateLight(light.id, { muted: !light.muted })}
                            >
                              {light.muted ? <IconEyeOff size={12} /> : <IconEye size={12} />}
                            </button>
                            {idx > 0 && (
                              <button
                                type="button"
                                className="mini-toggle"
                                title="Remove light"
                                aria-label="Remove light"
                                onClick={() => onRemoveLight(light.id)}
                              >
                                <IconTrash size={11} />
                              </button>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>

                  {!atCap && (
                    <button
                      type="button"
                      className="secondary-btn full-width"
                      onClick={() => {
                        const nextIdx = state.lighting.lights.length;
                        if (nextIdx >= 4) return;
                        const kind: LightKind =
                          nextIdx === 1 ? "fill" : nextIdx === 2 ? "rim" : "area";
                        const newId = `${kind}_${Date.now() % 10000}`;
                        const nextLight: LightEntry = {
                          id: newId,
                          kind,
                          azimuth_deg: kind === "rim" ? -140 : kind === "fill" ? -55 : 110,
                          elevation_deg: kind === "rim" ? 28 : 18,
                          distance: 2.5,
                          intensity: kind === "rim" ? 1.7 : 0.7,
                          color_mode: "kelvin",
                          kelvin: kind === "rim" ? 6500 : 5600,
                          tint_rgb: [1, 1, 1],
                          area_size: [1.2, 1.2],
                          enabled: true,
                          muted: false,
                          solo: false,
                          casts_shadow: false,
                        };
                        onUpdateState((s) =>
                          s.lighting.lights.length >= 4
                            ? s
                            : {
                                ...s,
                                lighting: {
                                  ...s.lighting,
                                  lights: [...s.lighting.lights, nextLight],
                                },
                              }
                        );
                        onSelectLight(newId);
                      }}
                    >
                      <IconPlus size={13} />
                      <span>Add Light ({state.lighting.lights.length}/4)</span>
                    </button>
                  )}
                </section>

                <section className={`inspector-section ${isMatcap ? "is-matcap-disabled" : ""}`}>
                  <div className="section-row-between">
                    <h2 className="section-label">Selected Light</h2>
                    <select
                      aria-label="Selected Light Type"
                      className="compact-select"
                      value={selectedLight.kind}
                      onChange={(e) =>
                        onUpdateLight(selectedLight.id, { kind: e.target.value as LightKind })
                      }
                    >
                      {LIGHT_KINDS.map((k) => (
                        <option key={k} value={k}>
                          {k.toUpperCase()}
                        </option>
                      ))}
                    </select>
                  </div>
                  {renderLightColorControls(selectedLight)}
                  <ScrubSlider
                    label="Intensity"
                    value={Math.round(selectedLight.intensity * 50)}
                    min={0}
                    max={300}
                    step={5}
                    defaultValue={100}
                    unit="%"
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(pct) =>
                      onUpdateLight(selectedLight.id, { intensity: pct / 50 })
                    }
                  />
                  <ScrubSlider
                    label="Softness"
                    value={Math.round((selectedLight.area_size[0] / 3) * 100)}
                    min={5}
                    max={100}
                    step={1}
                    defaultValue={40}
                    unit="%"
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(pct) => {
                      const sz = (pct / 100) * 3;
                      onUpdateLight(selectedLight.id, { area_size: [sz, sz] });
                    }}
                  />
                  <ScrubSlider
                    label="Azimuth"
                    value={selectedLight.azimuth_deg}
                    min={-180}
                    max={180}
                    step={1}
                    defaultValue={35}
                    unit="°"
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateLight(selectedLight.id, { azimuth_deg: v })
                    }
                  />
                  <ScrubSlider
                    label="Elevation"
                    value={selectedLight.elevation_deg}
                    min={-90}
                    max={90}
                    step={1}
                    defaultValue={28}
                    unit="°"
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateLight(selectedLight.id, { elevation_deg: v })
                    }
                  />
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={selectedLight.casts_shadow}
                      onChange={(e) =>
                        onUpdateLight(selectedLight.id, { casts_shadow: e.target.checked })
                      }
                    />
                    <span>Casts Shadow</span>
                  </label>
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={!state.ui.gizmos_auto_hide}
                      onChange={(e) =>
                        onUpdateState((s) => ({
                          ...s,
                          ui: { ...s.ui, gizmos_auto_hide: !e.target.checked },
                        }))
                      }
                    />
                    <span>Keep Light Gizmos Always Visible</span>
                  </label>
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={state.ui.gizmos_visible}
                      onChange={(e) =>
                        onUpdateState((s) => ({
                          ...s,
                          ui: { ...s.ui, gizmos_visible: e.target.checked },
                        }))
                      }
                    />
                    <span>Show Light Gizmos on Viewport</span>
                  </label>
                </section>

                <section className={`inspector-section ${isMatcap ? "is-matcap-disabled" : ""}`}>
                  <div className="section-row-between">
                    <h2 className="section-label">Gobo Projection</h2>
                    <div className="row gap-xs">
                      <button
                        type="button"
                        className={`mini-toggle ${
                          state.lighting.gobo_mode === "off" ? "is-active" : ""
                        }`}
                        aria-pressed={state.lighting.gobo_mode === "off"}
                        onClick={() =>
                          onUpdateState((s) => ({
                            ...s,
                            lighting: { ...s.lighting, gobo_mode: "off" },
                          }))
                        }
                      >
                        Off
                      </button>
                      <button
                        type="button"
                        className={`mini-toggle ${
                          state.lighting.gobo_mode === "custom" ? "is-active" : ""
                        }`}
                        title="Upload Custom Monochrome Gobo PNG"
                        onClick={() => goboInputRef.current?.click()}
                      >
                        PNG…
                      </button>
                      {state.lighting.gobo_asset_id && (
                        <button
                          type="button"
                          className="mini-toggle"
                          title={`Clear ${state.lighting.gobo_asset_id}`}
                          aria-label="Clear Custom Gobo PNG"
                          onClick={onClearGoboPng}
                        >
                          ×
                        </button>
                      )}
                    </div>
                  </div>
                  <div className="gobo-tile-grid" role="group" aria-label="Gobo Pattern Presets">
                    {BUILTIN_GOBO_TILES.map((g) => (
                      <button
                        key={g.id}
                        type="button"
                        className={`gobo-tile-btn ${
                          state.lighting.gobo_mode === g.id ? "is-active" : ""
                        }`}
                        aria-pressed={state.lighting.gobo_mode === g.id}
                        onClick={() =>
                          onUpdateState((s) => ({
                            ...s,
                            lighting: {
                              ...s.lighting,
                              gobo_mode: s.lighting.gobo_mode === g.id ? "off" : g.id,
                            },
                          }))
                        }
                      >
                        {renderGoboThumbSvg(g.id)}
                        <span>{g.label}</span>
                      </button>
                    ))}
                  </div>
                  {state.lighting.gobo_asset_id && (
                    <div className="mesh-report-line middle-truncate-label">
                      Custom: {middleTruncate(state.lighting.gobo_asset_id, 26)}
                    </div>
                  )}
                  {state.lighting.gobo_mode !== "off" && (
                    <>
                      <ScrubSlider
                        label="Gobo Scale"
                        value={state.lighting.gobo_scale}
                        min={0.25}
                        max={4}
                        step={0.05}
                        defaultValue={1}
                        decimals={2}
                        unit="×"
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateState((s) => ({
                            ...s,
                            lighting: { ...s.lighting, gobo_scale: v },
                          }))
                        }
                      />
                      <ScrubSlider
                        label="Gobo Rotation"
                        value={state.lighting.gobo_rotation_deg}
                        min={0}
                        max={360}
                        step={1}
                        defaultValue={0}
                        unit="°"
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateState((s) => ({
                            ...s,
                            lighting: { ...s.lighting, gobo_rotation_deg: v },
                          }))
                        }
                      />
                      <ScrubSlider
                        label="Gobo Softness"
                        value={Math.round(state.lighting.gobo_softness * 100)}
                        min={0}
                        max={100}
                        step={1}
                        defaultValue={25}
                        unit="%"
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(pct) =>
                          onUpdateState((s) => ({
                            ...s,
                            lighting: { ...s.lighting, gobo_softness: pct / 100 },
                          }))
                        }
                      />
                    </>
                  )}
                </section>

                <section className={`inspector-section ${isMatcap ? "is-matcap-disabled" : ""}`}>
                  <div className="section-row-between">
                    <h2 className="section-label">Hemisphere Bounce</h2>
                    <button
                      type="button"
                      className={`mini-toggle ${
                        state.lighting.hemisphere.enabled ? "is-active" : ""
                      }`}
                      aria-pressed={state.lighting.hemisphere.enabled}
                      onClick={() =>
                        onUpdateState((s) => ({
                          ...s,
                          lighting: {
                            ...s.lighting,
                            hemisphere: {
                              ...s.lighting.hemisphere,
                              enabled: !s.lighting.hemisphere.enabled,
                            },
                          },
                        }))
                      }
                    >
                      {state.lighting.hemisphere.enabled ? "On" : "Off"}
                    </button>
                  </div>
                  <div className="hemisphere-grid">
                    <div className="color-field">
                      <span className="control-label">Sky</span>
                      <ColorSwatchInput
                        value={state.lighting.hemisphere.sky_hex}
                        ariaLabel="Hemisphere Sky Bounce Color"
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(hex) =>
                          onUpdateState((s) => ({
                            ...s,
                            lighting: {
                              ...s.lighting,
                              hemisphere: { ...s.lighting.hemisphere, sky_hex: hex },
                            },
                          }))
                        }
                      />
                    </div>
                    <div className="color-field">
                      <span className="control-label">Ground</span>
                      <ColorSwatchInput
                        value={state.lighting.hemisphere.ground_hex}
                        ariaLabel="Hemisphere Ground Bounce Color"
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(hex) =>
                          onUpdateState((s) => ({
                            ...s,
                            lighting: {
                              ...s.lighting,
                              hemisphere: { ...s.lighting.hemisphere, ground_hex: hex },
                            },
                          }))
                        }
                      />
                    </div>
                  </div>
                  <ScrubSlider
                    label="Bounce Intensity"
                    value={state.lighting.hemisphere.intensity}
                    min={0}
                    max={3}
                    step={0.05}
                    defaultValue={0.5}
                    decimals={2}
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateState((s) => ({
                        ...s,
                        lighting: {
                          ...s.lighting,
                          hemisphere: { ...s.lighting.hemisphere, intensity: v },
                        },
                      }))
                    }
                  />
                </section>

                <section className="inspector-section">
                  <div className="section-row-between">
                    <h2 className="section-label">Shadow Blocker &amp; Study</h2>
                    <button
                      type="button"
                      className={`mini-toggle ${
                        state.lighting.shadow_blocker.enabled ? "is-active" : ""
                      }`}
                      aria-pressed={state.lighting.shadow_blocker.enabled}
                      onClick={() =>
                        onUpdateState((s) => ({
                          ...s,
                          lighting: {
                            ...s.lighting,
                            shadow_blocker: {
                              ...s.lighting.shadow_blocker,
                              enabled: !s.lighting.shadow_blocker.enabled,
                            },
                          },
                        }))
                      }
                    >
                      {state.lighting.shadow_blocker.enabled ? "On" : "Off"}
                    </button>
                  </div>
                  {state.lighting.shadow_blocker.enabled && (
                    <>
                      <ScrubSlider
                        label="Blocker Azimuth"
                        value={state.lighting.shadow_blocker.azimuth_deg}
                        min={-180}
                        max={180}
                        step={1}
                        defaultValue={0}
                        unit="°"
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateState((s) => ({
                            ...s,
                            lighting: {
                              ...s.lighting,
                              shadow_blocker: { ...s.lighting.shadow_blocker, azimuth_deg: v },
                            },
                          }))
                        }
                      />
                      <ScrubSlider
                        label="Blocker Elevation"
                        value={state.lighting.shadow_blocker.elevation_deg}
                        min={-90}
                        max={90}
                        step={1}
                        defaultValue={25}
                        unit="°"
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateState((s) => ({
                            ...s,
                            lighting: {
                              ...s.lighting,
                              shadow_blocker: { ...s.lighting.shadow_blocker, elevation_deg: v },
                            },
                          }))
                        }
                      />
                      <ScrubSlider
                        label="Blocker Size"
                        value={state.lighting.shadow_blocker.size}
                        min={0.1}
                        max={3}
                        step={0.05}
                        defaultValue={1.0}
                        decimals={2}
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateState((s) => ({
                            ...s,
                            lighting: {
                              ...s.lighting,
                              shadow_blocker: { ...s.lighting.shadow_blocker, size: v },
                            },
                          }))
                        }
                      />
                    </>
                  )}
                  <ScrubSlider
                    label="HDRI Intensity"
                    value={state.lighting.hdri.intensity}
                    min={0}
                    max={2}
                    step={0.02}
                    defaultValue={0.45}
                    decimals={2}
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateState((s) => ({
                        ...s,
                        lighting: {
                          ...s.lighting,
                          hdri: { ...s.lighting.hdri, intensity: v },
                        },
                      }))
                    }
                  />
                  <ScrubSlider
                    label="HDRI Rotation"
                    value={state.lighting.hdri.rotation_deg}
                    min={0}
                    max={360}
                    step={1}
                    defaultValue={0}
                    unit="°"
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateState((s) => ({
                        ...s,
                        lighting: {
                          ...s.lighting,
                          hdri: { ...s.lighting.hdri, rotation_deg: v },
                        },
                      }))
                    }
                  />
                  <ScrubSlider
                    label="Notan Threshold Bias"
                    value={state.value_study.notan_threshold_bias}
                    min={-0.5}
                    max={0.5}
                    step={0.01}
                    defaultValue={0}
                    decimals={2}
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateState((s) => ({
                        ...s,
                        value_study: { ...s.value_study, notan_threshold_bias: v },
                      }))
                    }
                  />
                  <ScrubSlider
                    label="Squint Blur"
                    value={state.value_study.squint_amount}
                    min={0.1}
                    max={1}
                    step={0.02}
                    defaultValue={0.5}
                    decimals={2}
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateState((s) => ({
                        ...s,
                        value_study: { ...s.value_study, squint_amount: v },
                      }))
                    }
                  />
                  <div className="section-row-between">
                    <span className="control-label">Tonemap</span>
                    <div className="seg-group" role="group" aria-label="Tonemap Curve">
                      <button
                        type="button"
                        className={`seg-btn ${state.value_study.tonemap === "agx" ? "is-active" : ""}`}
                        onClick={() =>
                          onUpdateState((s) => ({
                            ...s,
                            value_study: { ...s.value_study, tonemap: "agx" },
                          }))
                        }
                      >
                        AgX
                      </button>
                      <button
                        type="button"
                        className={`seg-btn ${state.value_study.tonemap === "neutral" ? "is-active" : ""}`}
                        onClick={() =>
                          onUpdateState((s) => ({
                            ...s,
                            value_study: { ...s.value_study, tonemap: "neutral" },
                          }))
                        }
                      >
                        Neutral
                      </button>
                    </div>
                  </div>
                  <div className={`color-field ${isMatcap ? "is-matcap-disabled" : ""}`}>
                    <span className="control-label">
                      Terminator Line {isMatcap ? "(Paused in MatCap)" : ""}
                    </span>
                    <ColorSwatchInput
                      value={state.value_study.terminator_color_hex}
                      ariaLabel="Terminator Overlay Color"
                      onDragStart={onSliderDragStart}
                      onDragEnd={onSliderDragEnd}
                      onChange={(hex) =>
                        onUpdateState((s) => ({
                          ...s,
                          value_study: { ...s.value_study, terminator_color_hex: hex },
                        }))
                      }
                    />
                  </div>
                </section>

                <section className={`inspector-section ${isMatcap ? "is-matcap-disabled" : ""}`}>
                  <h2 className="section-label">Studio HDRIs</h2>
                  <div className="option-grid">
                    {HDRIS.map((h) => (
                      <button
                        key={h.id}
                        type="button"
                        className={`option-btn ${
                          state.lighting.hdri.source === h.id ? "is-active" : ""
                        }`}
                        onClick={() =>
                          onUpdateState((s) => ({
                            ...s,
                            lighting: {
                              ...s.lighting,
                              hdri: { ...s.lighting.hdri, source: h.id },
                            },
                          }))
                        }
                      >
                        <IconHdri size={12} />
                        <span>{h.label}</span>
                      </button>
                    ))}
                    <button
                      type="button"
                      className={`option-btn ${
                        state.lighting.hdri.source === "custom" ? "is-active" : ""
                      }`}
                      title={customHdriName ?? "Import .hdr"}
                      onClick={() => hdriInputRef.current?.click()}
                    >
                      <IconUpload size={12} />
                      <span className="middle-truncate-label">
                        {customHdriName ? middleTruncate(customHdriName, 20) : "Import .hdr"}
                      </span>
                    </button>
                  </div>
                </section>

                <div className="accordion-group">
                  <button
                    type="button"
                    className="accordion-trigger"
                    aria-expanded={materialAccordionOpen}
                    onClick={() => setMaterialAccordionOpen((v) => !v)}
                  >
                    <span className="accordion-left">
                      {materialAccordionOpen ? (
                        <IconChevronDown size={13} />
                      ) : (
                        <IconChevronRight size={13} />
                      )}
                      <span>Quick Clay &amp; Planar</span>
                    </span>
                    <span className="accordion-meta">
                      {MATERIALS.find((m) => m.id === state.material.preset)?.label}
                    </span>
                  </button>
                  {materialAccordionOpen && (
                    <div className="accordion-body">
                      <label className="checkbox-row">
                        <input
                          type="checkbox"
                          checked={state.material.planar_shading}
                          onChange={(e) =>
                            onUpdateState((s) => ({
                              ...s,
                              material: { ...s.material, planar_shading: e.target.checked },
                            }))
                          }
                        />
                        <span>Instant Planar Shading</span>
                      </label>
                      <ScrubSlider
                        label="Roughness"
                        value={state.material.roughness}
                        min={0.04}
                        max={1}
                        step={0.02}
                        defaultValue={0.62}
                        decimals={2}
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateState((s) => ({
                            ...s,
                            material: { ...s.material, roughness: v },
                          }))
                        }
                      />
                    </div>
                  )}

                  <button
                    type="button"
                    className="accordion-trigger"
                    aria-expanded={rigAccordionOpen}
                    onClick={() => setRigAccordionOpen((v) => !v)}
                  >
                    <span className="accordion-left">
                      {rigAccordionOpen ? (
                        <IconChevronDown size={13} />
                      ) : (
                        <IconChevronRight size={13} />
                      )}
                      <span>{isHandActive ? "Hand Rig Quick Trim" : "Head Rig Quick Trim"}</span>
                    </span>
                    <span className="accordion-meta tnum">
                      {isHandActive
                        ? `${state.asset.hand_pose.mirror_left ? "L" : "R"} · ${Math.round(
                            state.asset.hand_pose.curl * 100
                          )}%`
                        : `${state.camera.focal_length_mm}mm`}
                    </span>
                  </button>
                  {rigAccordionOpen && (
                    <div className="accordion-body">
                      {isHandActive ? (
                        <>
                          <div className="section-row-between">
                            <span className="control-label">Laterality</span>
                            <div className="seg-group" role="group" aria-label="Hand Laterality">
                              <button
                                type="button"
                                className={`seg-btn ${
                                  state.asset.hand_pose.mirror_left ? "is-active" : ""
                                }`}
                                onClick={() => onSetHandParam("mirror_left", 1)}
                              >
                                L
                              </button>
                              <button
                                type="button"
                                className={`seg-btn ${
                                  !state.asset.hand_pose.mirror_left ? "is-active" : ""
                                }`}
                                onClick={() => onSetHandParam("mirror_left", 0)}
                              >
                                R
                              </button>
                            </div>
                          </div>
                          <ScrubSlider
                            label="Curl"
                            value={Math.round(state.asset.hand_pose.curl * 100)}
                            min={0}
                            max={100}
                            step={1}
                            unit="%"
                            onDragStart={onHandGestureStart}
                            onDragEnd={onHandGestureEnd}
                            onChange={(pct) => onSetHandParam("curl", pct / 100)}
                          />
                          <ScrubSlider
                            label="Spread"
                            value={Math.round(state.asset.hand_pose.spread * 100)}
                            min={-100}
                            max={100}
                            step={1}
                            unit="%"
                            onDragStart={onHandGestureStart}
                            onDragEnd={onHandGestureEnd}
                            onChange={(pct) => onSetHandParam("spread", pct / 100)}
                          />
                        </>
                      ) : (
                        <>
                          <ScrubSlider
                            label="Head Yaw"
                            value={state.asset.rig_pose_deg.head.yaw}
                            min={-65}
                            max={65}
                            step={1}
                            defaultValue={0}
                            unit="°"
                            onDragStart={onSliderDragStart}
                            onDragEnd={onSliderDragEnd}
                            onChange={(v) => updateHeadPose({ yaw: v })}
                          />
                          <ScrubSlider
                            label="Head Pitch"
                            value={state.asset.rig_pose_deg.head.pitch}
                            min={-45}
                            max={45}
                            step={1}
                            defaultValue={0}
                            unit="°"
                            onDragStart={onSliderDragStart}
                            onDragEnd={onSliderDragEnd}
                            onChange={(v) => updateHeadPose({ pitch: v })}
                          />
                        </>
                      )}
                    </div>
                  )}
                </div>
              </>
            )}

            {activeTab === "assets" && (
              <>
                <section className="inspector-section">
                  <div className="section-row-between">
                    <h2 className="section-label">Scene Slots (4)</h2>
                    <button
                      type="button"
                      className={`mini-toggle ${
                        state.asset.ground_plane_enabled ? "is-active" : ""
                      }`}
                      aria-pressed={state.asset.ground_plane_enabled}
                      onClick={() =>
                        onUpdateState((s) => ({
                          ...s,
                          asset: {
                            ...s.asset,
                            ground_plane_enabled: !s.asset.ground_plane_enabled,
                          },
                        }))
                      }
                    >
                      Ground
                    </button>
                  </div>
                  <div className="slot-strip" role="tablist" aria-label="4-Slot Scene">
                    {slots.map((slot) => {
                      const isSel = slot.slot_index === activeSlotIdx;
                      const shortLbl = slot.enabled
                        ? slot.label || slotShortLabel(slot.asset_id)
                        : "";
                      return (
                        <div
                          key={slot.slot_index}
                          className={`slot-chip ${isSel ? "is-active" : ""} ${
                            slot.enabled ? "is-occupied" : "is-empty"
                          }`}
                        >
                          <button
                            type="button"
                            role="tab"
                            aria-selected={isSel}
                            className="slot-chip-btn tnum"
                            title={
                              slot.enabled
                                ? `Slot ${slot.slot_index + 1}: ${slot.asset_id}`
                                : `Activate empty Slot ${slot.slot_index + 1}`
                            }
                            onClick={() => onSelectSlot(slot.slot_index)}
                          >
                            {slot.enabled
                              ? `${slot.slot_index + 1} ${shortLbl}`
                              : `+${slot.slot_index + 1}`}
                          </button>
                          {slot.enabled && enabledSlotCount > 1 && (
                            <button
                              type="button"
                              className="slot-chip-clear"
                              title={`Clear Slot ${slot.slot_index + 1}`}
                              aria-label={`Clear Slot ${slot.slot_index + 1}`}
                              onClick={(e) => {
                                e.stopPropagation();
                                onClearSlot(slot.slot_index);
                              }}
                            >
                              ×
                            </button>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </section>

                <section className="inspector-section">
                  <div className="section-row-between">
                    <h2 className="section-label tnum">
                      Slot {activeSlotIdx + 1} Transform
                    </h2>
                    <button
                      type="button"
                      className="btn-secondary btn-xs"
                      disabled={!activeSlot.enabled}
                      onClick={onResetSlotTransform}
                    >
                      Reset Transform
                    </button>
                  </div>
                  {activeSlot.enabled ? (
                    <>
                      <ScrubSlider
                        label="Position X"
                        value={activeSlot.position[0]}
                        min={-5}
                        max={5}
                        step={0.05}
                        defaultValue={0}
                        decimals={2}
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateSlotTransform(
                            { position: [v, activeSlot.position[1], activeSlot.position[2]] },
                            false
                          )
                        }
                      />
                      <ScrubSlider
                        label="Position Y"
                        value={activeSlot.position[1]}
                        min={-5}
                        max={5}
                        step={0.05}
                        defaultValue={0}
                        decimals={2}
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateSlotTransform(
                            { position: [activeSlot.position[0], v, activeSlot.position[2]] },
                            false
                          )
                        }
                      />
                      <ScrubSlider
                        label="Position Z"
                        value={activeSlot.position[2]}
                        min={-5}
                        max={5}
                        step={0.05}
                        defaultValue={0}
                        decimals={2}
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateSlotTransform(
                            { position: [activeSlot.position[0], activeSlot.position[1], v] },
                            false
                          )
                        }
                      />
                      <ScrubSlider
                        label="Rotation X"
                        value={activeSlot.rotation_deg[0]}
                        min={-180}
                        max={180}
                        step={1}
                        defaultValue={0}
                        unit="°"
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateSlotTransform(
                            {
                              rotation_deg: [
                                v,
                                activeSlot.rotation_deg[1],
                                activeSlot.rotation_deg[2],
                              ],
                            },
                            false
                          )
                        }
                      />
                      <ScrubSlider
                        label="Rotation Y"
                        value={activeSlot.rotation_deg[1]}
                        min={-180}
                        max={180}
                        step={1}
                        defaultValue={0}
                        unit="°"
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateSlotTransform(
                            {
                              rotation_deg: [
                                activeSlot.rotation_deg[0],
                                v,
                                activeSlot.rotation_deg[2],
                              ],
                            },
                            false
                          )
                        }
                      />
                      <ScrubSlider
                        label="Rotation Z"
                        value={activeSlot.rotation_deg[2]}
                        min={-180}
                        max={180}
                        step={1}
                        defaultValue={0}
                        unit="°"
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) =>
                          onUpdateSlotTransform(
                            {
                              rotation_deg: [
                                activeSlot.rotation_deg[0],
                                activeSlot.rotation_deg[1],
                                v,
                              ],
                            },
                            false
                          )
                        }
                      />
                      <ScrubSlider
                        label="Scale"
                        value={activeSlot.scale}
                        min={0.1}
                        max={4}
                        step={0.02}
                        defaultValue={1}
                        decimals={2}
                        unit="×"
                        onDragStart={onSliderDragStart}
                        onDragEnd={onSliderDragEnd}
                        onChange={(v) => onUpdateSlotTransform({ scale: v }, false)}
                      />

                      {!isHandAsset(activeSlot.asset_id) && (
                        <div className="socket-row">
                          <span className="control-label">Attach to Hand Socket</span>
                          <div
                            className="seg-group"
                            role="group"
                            aria-label="Attach to Hand Socket"
                          >
                            {(["none", "palm", "pinch"] as const).map((sock) => (
                              <button
                                key={sock}
                                type="button"
                                disabled={
                                  sock !== "none" &&
                                  (handHostSlot === null || handHostSlot === activeSlotIdx)
                                }
                                className={`seg-btn ${
                                  activeSlot.attach_socket === sock ? "is-active" : ""
                                }`}
                                onClick={() => onSetSlotSocket(sock)}
                              >
                                {sock === "none"
                                  ? "None"
                                  : sock === "palm"
                                    ? "Palm"
                                    : "Pinch"}
                              </button>
                            ))}
                          </div>
                        </div>
                      )}
                    </>
                  ) : (
                    <p className="helper-copy">
                      Slot {activeSlotIdx + 1} is empty — select any model or prop below to place it here.
                    </p>
                  )}
                </section>

                <section className="inspector-section">
                  <div className="section-row-between">
                    <h2 className="section-label">Heads &amp; Busts (5)</h2>
                  </div>
                  {totalModelsCount >= 10 && (
                    <input
                      type="search"
                      className="list-search-input"
                      placeholder="Filter models & props…"
                      aria-label="Filter models and props"
                      value={modelSearch}
                      onChange={(e) => setModelSearch(e.target.value)}
                    />
                  )}
                  <div className="model-stack">
                    {BUILTIN_HEAD_MODELS.filter((m) => matchesModelSearch(m.label)).map((m) => (
                      <button
                        key={m.id}
                        type="button"
                        className={`model-row-btn ${
                          activeSlotAssetId === m.id ? "is-active" : ""
                        }`}
                        onClick={() => onSelectAsset(m.id)}
                      >
                        <span>{m.label}</span>
                      </button>
                    ))}
                  </div>
                </section>

                <section className="inspector-section">
                  <h2 className="section-label">Hands &amp; Anatomy (1)</h2>
                  <div className="model-stack">
                    {BUILTIN_HAND_MODELS.filter((m) => matchesModelSearch(m.label)).map((m) => (
                      <button
                        key={m.id}
                        type="button"
                        className={`model-row-btn ${
                          activeSlotAssetId === m.id ? "is-active" : ""
                        }`}
                        onClick={() => onSelectAsset(m.id)}
                      >
                        <span>{m.label}</span>
                      </button>
                    ))}
                  </div>
                </section>

                <section className="inspector-section">
                  <h2 className="section-label">Primitives (6)</h2>
                  <div className="option-grid">
                    {PRIMITIVE_MODELS.filter((a) => matchesModelSearch(a.label)).map((a) => (
                      <button
                        key={a.id}
                        type="button"
                        className={`option-btn ${
                          activeSlotAssetId === a.id ? "is-active" : ""
                        }`}
                        onClick={() => onSelectAsset(a.id)}
                      >
                        {a.label}
                      </button>
                    ))}
                  </div>
                </section>

                <section className="inspector-section">
                  <h2 className="section-label">Props (3)</h2>
                  <div className="option-grid">
                    {BUILTIN_PROP_MODELS.filter((p) => matchesModelSearch(p.label)).map((p) => (
                      <button
                        key={p.id}
                        type="button"
                        className={`option-btn ${
                          activeSlotAssetId === p.id ? "is-active" : ""
                        }`}
                        onClick={() => onSelectAsset(p.id)}
                      >
                        {p.shortLabel}
                      </button>
                    ))}
                  </div>
                </section>

                <section className="inspector-section">
                  <h2 className="section-label">Import &amp; Auto-Optimize</h2>
                  <button
                    type="button"
                    className="primary-btn full-width"
                    disabled={importingMesh}
                    onClick={() => meshInputRef.current?.click()}
                  >
                    <IconUpload size={14} />
                    <span>
                      {importingMesh
                        ? "Optimizing & Building Tangents..."
                        : "Import .glb / .obj / .fbx"}
                    </span>
                  </button>
                  {lastMeshReport && (
                    <div className="mesh-report-box tnum">
                      {lastMeshReport.was_decimated
                        ? `Auto-optimized: ${lastMeshReport.original_tris.toLocaleString()} -> ${lastMeshReport.final_tris.toLocaleString()} tris`
                        : `Mesh ready: ${lastMeshReport.final_tris.toLocaleString()} tris`}
                    </div>
                  )}
                  <p className="helper-copy">
                    Drop any .glb, .obj, or .fbx onto the canvas. High-poly scans are welded and simplified automatically in Settings → Models.
                  </p>

                  {userModels.length > 0 && (
                    <div className="user-models-list">
                      {userModels
                        .filter((m) => matchesModelSearch(m.filename))
                        .map((model) => (
                          <div
                            key={model.assetId}
                            className={`user-model-row ${
                              activeSlotAssetId === model.assetId ? "is-active" : ""
                            }`}
                          >
                            <button
                              type="button"
                              className="link-btn middle-truncate-label"
                              title={model.filename}
                              onClick={() => onSelectAsset(model.assetId)}
                            >
                              {middleTruncate(model.filename, 24)}
                            </button>
                          {confirmDeleteModelId === model.assetId ? (
                            <div className="row gap-xs">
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
                                  onDeleteUserModel(model.assetId);
                                }}
                              >
                                Confirm
                              </button>
                            </div>
                          ) : (
                            <button
                              type="button"
                              className="mini-toggle"
                              title="Delete imported model"
                              aria-label={`Delete ${model.filename}`}
                              onClick={() => setConfirmDeleteModelId(model.assetId)}
                            >
                              <IconTrash size={12} />
                            </button>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </section>

                <section className="inspector-section">
                  <h2 className="section-label">Model Turntable</h2>
                  <ScrubSlider
                    label="Turntable Yaw"
                    value={state.asset.turntable_deg.yaw}
                    min={-180}
                    max={180}
                    step={1}
                    defaultValue={0}
                    unit="°"
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) => updateTurntable({ yaw: v })}
                  />
                  <ScrubSlider
                    label="Turntable Pitch"
                    value={state.asset.turntable_deg.pitch}
                    min={-90}
                    max={90}
                    step={1}
                    defaultValue={0}
                    unit="°"
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) => updateTurntable({ pitch: v })}
                  />
                  <ScrubSlider
                    label="Turntable Roll"
                    value={state.asset.turntable_deg.roll}
                    min={-180}
                    max={180}
                    step={1}
                    defaultValue={0}
                    unit="°"
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) => updateTurntable({ roll: v })}
                  />
                </section>
              </>
            )}

            {activeTab === "material" && (
              <>
                <section className="inspector-section">
                  <div className="section-row-between">
                    <h2 className="section-label">Surface Shader</h2>
                    <button
                      type="button"
                      className={`mini-toggle ${state.material.planar_shading ? "is-active" : ""}`}
                      aria-pressed={state.material.planar_shading}
                      onClick={() =>
                        onUpdateState((s) => ({
                          ...s,
                          material: { ...s.material, planar_shading: !s.material.planar_shading },
                        }))
                      }
                    >
                      Planar
                    </button>
                  </div>
                  <div className="option-grid">
                    {MATERIALS.map((m) => (
                      <button
                        key={m.id}
                        type="button"
                        className={`option-btn has-swatch ${
                          state.material.preset === m.id ? "is-active" : ""
                        }`}
                        onClick={() => onSelectMaterial(m.id)}
                      >
                        <span
                          className="option-swatch"
                          style={{ backgroundColor: m.swatch }}
                          aria-hidden="true"
                        />
                        <span>{m.label}</span>
                      </button>
                    ))}
                  </div>
                </section>

                {state.material.preset === "toon" && (
                  <section className="inspector-section">
                    <h2 className="section-label">Cel / Toon Shading</h2>
                    <div className="toon-steps-row">
                      <span className="control-label">Bands</span>
                      <div className="seg-group" role="group" aria-label="Toon Steps">
                        {[2, 3, 4, 5, 6].map((n) => (
                          <button
                            key={n}
                            type="button"
                            className={`seg-btn tnum ${
                              state.material.toon_steps === n ? "is-active" : ""
                            }`}
                            onClick={() =>
                              onUpdateState((s) => ({
                                ...s,
                                material: { ...s.material, toon_steps: n },
                              }))
                            }
                          >
                            {n}
                          </button>
                        ))}
                      </div>
                    </div>
                    <ScrubSlider
                      label="Step Hardness"
                      value={Math.round(state.material.toon_hardness * 100)}
                      min={0}
                      max={100}
                      step={1}
                      defaultValue={85}
                      unit="%"
                      onDragStart={onSliderDragStart}
                      onDragEnd={onSliderDragEnd}
                      onChange={(pct) =>
                        onUpdateState((s) => ({
                          ...s,
                          material: { ...s.material, toon_hardness: pct / 100 },
                        }))
                      }
                    />
                  </section>
                )}

                {state.material.preset === "hair" && (
                  <section className="inspector-section">
                    <h2 className="section-label">Hair Strand Specular</h2>
                    <ScrubSlider
                      label="Anisotropy"
                      value={Math.round(state.material.hair_anisotropy * 100)}
                      min={0}
                      max={100}
                      step={1}
                      defaultValue={72}
                      unit="%"
                      onDragStart={onSliderDragStart}
                      onDragEnd={onSliderDragEnd}
                      onChange={(pct) =>
                        onUpdateState((s) => ({
                          ...s,
                          material: { ...s.material, hair_anisotropy: pct / 100 },
                        }))
                      }
                    />
                  </section>
                )}

                {state.material.preset === "cloth" && (
                  <section className="inspector-section">
                    <h2 className="section-label">Fabric Grazing Sheen</h2>
                    <ScrubSlider
                      label="Cloth Sheen"
                      value={Math.round(state.material.cloth_sheen * 100)}
                      min={0}
                      max={100}
                      step={1}
                      defaultValue={65}
                      unit="%"
                      onDragStart={onSliderDragStart}
                      onDragEnd={onSliderDragEnd}
                      onChange={(pct) =>
                        onUpdateState((s) => ({
                          ...s,
                          material: { ...s.material, cloth_sheen: pct / 100 },
                        }))
                      }
                    />
                  </section>
                )}

                {state.material.preset === "ceramic" && (
                  <section className="inspector-section">
                    <h2 className="section-label">Ceramic Glaze</h2>
                    <ScrubSlider
                      label="Clearcoat"
                      value={Math.round(state.material.ceramic_clearcoat * 100)}
                      min={0}
                      max={100}
                      step={1}
                      defaultValue={85}
                      unit="%"
                      onDragStart={onSliderDragStart}
                      onDragEnd={onSliderDragEnd}
                      onChange={(pct) =>
                        onUpdateState((s) => ({
                          ...s,
                          material: { ...s.material, ceramic_clearcoat: pct / 100 },
                        }))
                      }
                    />
                  </section>
                )}

                {isMatcap && (
                  <section className="inspector-section">
                    <div className="section-row-between">
                      <h2 className="section-label">MatCap Sphere</h2>
                      <div className="row gap-xs">
                        <button
                          type="button"
                          className="btn-secondary btn-xs"
                          onClick={() => matcapInputRef.current?.click()}
                        >
                          <IconUpload size={11} />
                          <span>PNG…</span>
                        </button>
                        {state.material.matcap_asset_id && (
                          <button
                            type="button"
                            className="mini-toggle"
                            title="Clear Custom MatCap PNG"
                            aria-label="Clear Custom MatCap PNG"
                            onClick={onClearMatcapPng}
                          >
                            ×
                          </button>
                        )}
                      </div>
                    </div>
                    <div className="matcap-sphere-grid" role="group" aria-label="Built-in MatCap Spheres">
                      {MATCAP_SPHERES.map((mc) => (
                        <button
                          key={mc.id}
                          type="button"
                          className={`matcap-tile-btn ${
                            !state.material.matcap_asset_id &&
                            state.material.matcap_preset_id === mc.id
                              ? "is-active"
                              : ""
                          }`}
                          onClick={() =>
                            onUpdateState((s) => ({
                              ...s,
                              material: {
                                ...s.material,
                                preset: "matcap",
                                matcap_preset_id: mc.id,
                                matcap_asset_id: null,
                              },
                            }))
                          }
                        >
                          <span
                            className="matcap-sphere-thumb"
                            style={{ background: mc.gradient }}
                            aria-hidden="true"
                          />
                          <span>{mc.label}</span>
                        </button>
                      ))}
                    </div>
                    {state.material.matcap_asset_id && (
                      <div className="mesh-report-line middle-truncate-label">
                        Custom: {middleTruncate(state.material.matcap_asset_id, 26)}
                      </div>
                    )}
                    <div className="matcap-passive-banner" role="note">
                      Baked lighting active — scene lights, Gobo, and Terminator are disabled.
                    </div>
                  </section>
                )}

                <section className="inspector-section">
                  <div className="section-row-between">
                    <h2 className="section-label">Shadow Analysis</h2>
                    <button
                      type="button"
                      disabled={isMatcap}
                      className={`mini-toggle ${
                        state.value_study.form_vs_cast_shadow_mode && !isMatcap ? "is-active" : ""
                      }`}
                      aria-pressed={state.value_study.form_vs_cast_shadow_mode && !isMatcap}
                      onClick={() =>
                        onUpdateState((s) => ({
                          ...s,
                          value_study: {
                            ...s.value_study,
                            form_vs_cast_shadow_mode: !s.value_study.form_vs_cast_shadow_mode,
                          },
                        }))
                      }
                    >
                      {state.value_study.form_vs_cast_shadow_mode ? "On" : "Off"}
                    </button>
                  </div>
                  <p className="helper-copy">
                    Form vs Cast Shadow splits soft turning planes (slate) from cast occlusion (ochre).
                  </p>
                </section>

                <section className="inspector-section">
                  <h2 className="section-label">Albedo &amp; Subsurface</h2>
                  <div className="row-inline">
                    <ColorSwatchInput
                      value={state.material.albedo_srgb}
                      ariaLabel="Material Albedo Color"
                      onDragStart={onSliderDragStart}
                      onDragEnd={onSliderDragEnd}
                      onChange={(hex) =>
                        onUpdateState((s) => ({
                          ...s,
                          material: { ...s.material, albedo_srgb: hex },
                        }))
                      }
                    />
                    {CLAY_SWATCHES.map((hex) => (
                      <button
                        key={hex}
                        type="button"
                        className={`swatch-btn ${
                          state.material.albedo_srgb.toUpperCase() === hex ? "is-active" : ""
                        }`}
                        style={{ backgroundColor: hex }}
                        aria-label={`Use swatch ${hex}`}
                        onClick={() =>
                          onUpdateState((s) => ({
                            ...s,
                            material: { ...s.material, albedo_srgb: hex },
                          }))
                        }
                      />
                    ))}
                  </div>
                  <div className="color-field">
                    <span className="control-label">SSS Scatter Tint</span>
                    <ColorSwatchInput
                      value={state.material.sss_scatter_hex}
                      ariaLabel="Skin SSS Scatter Tint"
                      onDragStart={onSliderDragStart}
                      onDragEnd={onSliderDragEnd}
                      onChange={(hex) =>
                        onUpdateState((s) => ({
                          ...s,
                          material: { ...s.material, sss_scatter_hex: hex },
                        }))
                      }
                    />
                  </div>
                </section>

                <section className="inspector-section">
                  <h2 className="section-label">PBR &amp; Skin Parameters</h2>
                  <ScrubSlider
                    label="Roughness"
                    value={state.material.roughness}
                    min={0.04}
                    max={1}
                    step={0.02}
                    defaultValue={0.62}
                    decimals={2}
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateState((s) => ({
                        ...s,
                        material: { ...s.material, roughness: v },
                      }))
                    }
                  />
                  <ScrubSlider
                    label="Metallic"
                    value={state.material.metallic}
                    min={0}
                    max={1}
                    step={0.02}
                    defaultValue={0}
                    decimals={2}
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateState((s) => ({
                        ...s,
                        material: { ...s.material, metallic: v },
                      }))
                    }
                  />
                  <ScrubSlider
                    label="Skin SSS Weight"
                    value={state.material.sss_weight}
                    min={0}
                    max={1}
                    step={0.02}
                    defaultValue={0}
                    decimals={2}
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateState((s) => ({
                        ...s,
                        material: { ...s.material, sss_weight: v },
                      }))
                    }
                  />
                  <ScrubSlider
                    label="Fresnel Rim"
                    value={state.material.fresnel_rim_weight}
                    min={0}
                    max={1}
                    step={0.02}
                    defaultValue={0.25}
                    decimals={2}
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateState((s) => ({
                        ...s,
                        material: { ...s.material, fresnel_rim_weight: v },
                      }))
                    }
                  />
                </section>
              </>
            )}

            {activeTab === "rig" && (
              <>
                {isHandActive && (
                  <HandPoseSection
                    variant="advanced"
                    handPose={state.asset.hand_pose}
                    selectedPart={selectedHandPart}
                    subTab={handRigSubTab}
                    activePropId={activePropId}
                    customPoses={customHandPoses}
                    onSubTabChange={onHandRigSubTabChange}
                    onSelectPart={onSelectHandPart}
                    onSetParam={onSetHandParam}
                    onApplyPreset={onApplyHandPreset}
                    onResetPose={onResetHandPose}
                    onGestureStart={onHandGestureStart}
                    onGestureEnd={onHandGestureEnd}
                    onSelectHoldingProp={onSelectHoldingProp}
                    onSaveCustomPose={onSaveCustomHandPose}
                    onApplyCustomPose={onApplyCustomHandPose}
                    onDeleteCustomPose={onDeleteCustomHandPose}
                  />
                )}

                <section className="inspector-section">
                  <div className="section-row-between">
                    <h2 className="section-label">Camera Slots (1–3)</h2>
                    <div className="row-inline">
                      <button
                        type="button"
                        className={`mini-toggle ${state.camera.flip_h ? "is-active" : ""}`}
                        onClick={() =>
                          onUpdateState((s) => ({
                            ...s,
                            camera: { ...s.camera, flip_h: !s.camera.flip_h },
                          }))
                        }
                      >
                        Flip H
                      </button>
                      <button
                        type="button"
                        className={`mini-toggle ${state.camera.locked ? "is-active" : ""}`}
                        onClick={() =>
                          onUpdateState((s) => ({
                            ...s,
                            camera: { ...s.camera, locked: !s.camera.locked },
                          }))
                        }
                      >
                        {state.camera.locked ? "Locked" : "Lock"}
                      </button>
                    </div>
                  </div>
                  <div className="cam-slots-grid">
                    {[0, 1, 2].map((idx) => {
                      const slot = state.camera.slots[idx];
                      const hasSaved = slot !== null;
                      return (
                        <div
                          key={idx}
                          className={`cam-slot-card ${hasSaved ? "has-saved" : ""}`}
                        >
                          <button
                            type="button"
                            className={`cam-slot-load tnum ${hasSaved ? "has-saved" : ""}`}
                            title={
                              slot
                                ? `Load Slot ${idx + 1} (${slot.focal_length_mm}mm)`
                                : `Slot ${idx + 1} empty`
                            }
                            onClick={() => onRecallCameraSlot(idx)}
                            disabled={!hasSaved}
                          >
                            Cam {idx + 1}
                          </button>
                          <button
                            type="button"
                            className="cam-slot-save"
                            title={`Save current view to Slot ${idx + 1}`}
                            onClick={() => onSaveCameraSlot(idx)}
                          >
                            Save
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </section>

                <section className="inspector-section">
                  <h2 className="section-label">Portrait Lens &amp; Projection</h2>
                  <div className="seg-group full-width">
                    <button
                      type="button"
                      className={`seg-btn ${
                        state.camera.projection === "perspective" ? "is-active" : ""
                      }`}
                      onClick={() =>
                        onUpdateState((s) => ({
                          ...s,
                          camera: { ...s.camera, projection: "perspective" },
                        }))
                      }
                    >
                      Perspective
                    </button>
                    <button
                      type="button"
                      className={`seg-btn ${
                        state.camera.projection === "ortho" ? "is-active" : ""
                      }`}
                      onClick={() =>
                        onUpdateState((s) => ({
                          ...s,
                          camera: { ...s.camera, projection: "ortho" },
                        }))
                      }
                    >
                      Orthographic
                    </button>
                  </div>
                  <div className="option-grid">
                    {LENSES.map((mm) => (
                      <button
                        key={mm}
                        type="button"
                        className={`option-btn tnum ${
                          state.camera.focal_length_mm === mm ? "is-active" : ""
                        }`}
                        onClick={() =>
                          onUpdateState((s) => ({
                            ...s,
                            camera: { ...s.camera, focal_length_mm: mm },
                          }))
                        }
                      >
                        {mm}mm
                      </button>
                    ))}
                  </div>
                  <ScrubSlider
                    label="Exposure EV"
                    value={state.lighting.exposure_ev}
                    min={-3}
                    max={3}
                    step={0.1}
                    defaultValue={0}
                    decimals={1}
                    unit=" EV"
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateState((s) => ({
                        ...s,
                        lighting: { ...s.lighting, exposure_ev: v },
                      }))
                    }
                  />
                  <ScrubSlider
                    label="Camera Distance"
                    value={state.camera.distance}
                    min={1.5}
                    max={18}
                    step={0.1}
                    defaultValue={4.0}
                    decimals={1}
                    unit="m"
                    onDragStart={onSliderDragStart}
                    onDragEnd={onSliderDragEnd}
                    onChange={(v) =>
                      onUpdateState((s) => ({
                        ...s,
                        camera: { ...s.camera, distance: v },
                      }))
                    }
                  />
                </section>

                {!isHandActive && (
                  <section className="inspector-section">
                    <h2 className="section-label">Head Rig Pose</h2>
                    <ScrubSlider
                      label="Head Yaw"
                      value={state.asset.rig_pose_deg.head.yaw}
                      min={-75}
                      max={75}
                      step={1}
                      defaultValue={0}
                      unit="°"
                      onDragStart={onSliderDragStart}
                      onDragEnd={onSliderDragEnd}
                      onChange={(v) => updateHeadPose({ yaw: v })}
                    />
                    <ScrubSlider
                      label="Head Pitch"
                      value={state.asset.rig_pose_deg.head.pitch}
                      min={-50}
                      max={50}
                      step={1}
                      defaultValue={0}
                      unit="°"
                      onDragStart={onSliderDragStart}
                      onDragEnd={onSliderDragEnd}
                      onChange={(v) => updateHeadPose({ pitch: v })}
                    />
                    <ScrubSlider
                      label="Head Roll"
                      value={state.asset.rig_pose_deg.head.roll}
                      min={-45}
                      max={45}
                      step={1}
                      defaultValue={0}
                      unit="°"
                      onDragStart={onSliderDragStart}
                      onDragEnd={onSliderDragEnd}
                      onChange={(v) => updateHeadPose({ roll: v })}
                    />
                    <button
                      type="button"
                      className="secondary-btn full-width"
                      onClick={() => updateHeadPose({ yaw: 0, pitch: 0, roll: 0 })}
                    >
                      Reset Head Pose
                    </button>
                  </section>
                )}
              </>
            )}

            {activeTab === "presets" && (
              <>
                <section className="inspector-section">
                  <h2 className="section-label">PNG Reference Bridge</h2>
                  <div className="row-inline">
                    <button
                      type="button"
                      className="primary-btn"
                      style={{ flex: 1 }}
                      onClick={onCopyPngClipboard}
                    >
                      <IconCopy size={13} />
                      <span>Copy PNG</span>
                    </button>
                    <button
                      type="button"
                      className="secondary-btn"
                      style={{ flex: 1 }}
                      onClick={onExportPng}
                    >
                      <IconDownload size={13} />
                      <span>Save PNG</span>
                    </button>
                  </div>
                  <div className="row-inline">
                    <button
                      type="button"
                      className="secondary-btn"
                      style={{ flex: 1 }}
                      onClick={onCopyContactSheet}
                    >
                      <IconCopy size={12} />
                      <span>Copy Sheet</span>
                    </button>
                    <button
                      type="button"
                      className="secondary-btn"
                      style={{ flex: 1 }}
                      onClick={onExportContactSheet}
                    >
                      <IconDownload size={12} />
                      <span>Save Sheet</span>
                    </button>
                  </div>
                  <div className="row-inline">
                    <button
                      type="button"
                      className="secondary-btn"
                      style={{ flex: 1 }}
                      onClick={() => pngCardInputRef.current?.click()}
                    >
                      <IconUpload size={12} />
                      <span>Load PNG Card</span>
                    </button>
                  </div>
                  <p className="helper-copy">
                    Every exported PNG embeds a portable heliodon_state_v2 Scene Card. Drop any Heliodon PNG onto the viewport to restore it.
                  </p>
                </section>

                <section className="inspector-section">
                  <h2 className="section-label">Shared Preset Library</h2>
                  <div className="row-inline">
                    <input
                      type="text"
                      className="text-input"
                      aria-label="Preset Name"
                      placeholder="Preset name"
                      value={presetName}
                      onChange={(e) => setPresetName(e.target.value)}
                    />
                    <button
                      type="button"
                      className="primary-btn"
                      onClick={() => presetName.trim() && onSavePreset(presetName.trim())}
                    >
                      Save
                    </button>
                  </div>
                  <div className="row-inline">
                    <button
                      type="button"
                      className="secondary-btn"
                      style={{ flex: 1 }}
                      onClick={() => presetInputRef.current?.click()}
                    >
                      Import .json
                    </button>
                    <button
                      type="button"
                      className="secondary-btn"
                      style={{ flex: 1 }}
                      onClick={onExportPresetsJson}
                    >
                      Export .json
                    </button>
                  </div>
                  <label className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={state.sync_meta.live_sync_enabled}
                      onChange={(e) => onToggleAtelierBridge(e.target.checked)}
                    />
                    <span>Atelier Bridge (Krita Sync)</span>
                  </label>
                </section>

                <section className="inspector-section">
                  <h2 className="section-label">Saved Presets ({presets.length})</h2>
                  {presets.length >= 10 && (
                    <input
                      type="search"
                      className="list-search-input"
                      placeholder="Filter presets…"
                      aria-label="Filter saved presets"
                      value={presetSearch}
                      onChange={(e) => setPresetSearch(e.target.value)}
                    />
                  )}
                  {presets.length === 0 ? (
                    <p className="helper-copy">
                      No saved presets yet. Save a lighting setup to share it with Krita and Android.
                    </p>
                  ) : (
                    presets
                      .filter((p) =>
                        !presetSearch.trim()
                          ? true
                          : p.name.toLowerCase().includes(presetSearch.trim().toLowerCase())
                      )
                      .map((p) => (
                      <div key={p.id} className="preset-row">
                        <button
                          type="button"
                          className="link-btn middle-truncate-label"
                          title={p.name}
                          onClick={() => onLoadPreset(p.id)}
                        >
                          {middleTruncate(p.name, 24)}
                        </button>
                        {confirmDeletePresetId === p.id ? (
                          <div className="row gap-xs">
                            <button
                              type="button"
                              className="btn-xs btn-secondary"
                              onClick={() => setConfirmDeletePresetId(null)}
                            >
                              Cancel
                            </button>
                            <button
                              type="button"
                              className="btn-xs btn-danger"
                              onClick={() => {
                                setConfirmDeletePresetId(null);
                                onDeletePreset(p.id);
                              }}
                            >
                              Confirm
                            </button>
                          </div>
                        ) : (
                          <button
                            type="button"
                            className="mini-toggle"
                            aria-label={`Delete ${p.name}`}
                            onClick={() => setConfirmDeletePresetId(p.id)}
                          >
                            <IconTrash size={12} />
                          </button>
                        )}
                      </div>
                    ))
                  )}
                </section>
              </>
            )}
          </div>
        </div>
      )}
    </aside>
  );
};

export const InspectorPanel = React.memo(InspectorPanelInner);
