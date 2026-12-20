import React, { useEffect, useState } from "react";
import {
  findShortcutConflict,
  formatShortcutFromEvent,
  SHORTCUT_META,
  type AppSettings,
  type RenderResolutionCap,
  type ShortcutAction,
} from "../lib/settings";
import type { UserModelInfo } from "../types/heliodon";
import { IconClose, IconReset, IconTrash } from "./Icons";
import { ScrubSlider } from "./ScrubSlider";

type SettingsTab = "general" | "shortcuts" | "models";

interface SettingsModalProps {
  open: boolean;
  settings: AppSettings;
  userModels: UserModelInfo[];
  activeAssetId: string;
  onClose: () => void;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  onUpdateShortcut: (action: ShortcutAction, binding: string) => void;
  onResetShortcuts: () => void;
  onLoadAsset: (assetId: string) => void;
  onDeleteUserModel: (assetId: string) => void;
  onResetAllScene: () => void;
}

const BUDGET_OPTIONS: Array<20000 | 35000 | 45000 | 60000> = [20000, 35000, 45000, 60000];
const RESOLUTION_CAP_OPTIONS: ReadonlyArray<{ value: RenderResolutionCap; label: string }> = [
  { value: 1280, label: "1280px" },
  { value: 1600, label: "1600px" },
  { value: 1920, label: "1920px" },
  { value: 4096, label: "Native" },
];

const SettingsModalInner: React.FC<SettingsModalProps> = ({
  open,
  settings,
  userModels,
  activeAssetId,
  onClose,
  onUpdateSettings,
  onUpdateShortcut,
  onResetShortcuts,
  onLoadAsset,
  onDeleteUserModel,
  onResetAllScene,
}) => {
  const [tab, setTab] = useState<SettingsTab>("general");
  const [recordingAction, setRecordingAction] = useState<ShortcutAction | null>(null);
  const [confirmSceneReset, setConfirmSceneReset] = useState(false);
  const [confirmDeleteModelId, setConfirmDeleteModelId] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      setRecordingAction(null);
      setConfirmSceneReset(false);
      setConfirmDeleteModelId(null);
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (recordingAction) {
        e.preventDefault();
        e.stopPropagation();
        if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
          setRecordingAction(null);
          return;
        }
        const formatted = formatShortcutFromEvent(e);
        if (formatted) {
          onUpdateShortcut(recordingAction, formatted);
          setRecordingAction(null);
        }
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [open, recordingAction, onUpdateShortcut, onClose]);

  if (!open) return null;

  return (
    <div
      className="settings-backdrop"
      role="presentation"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !recordingAction) {
          onClose();
        }
      }}
    >
      <div
        className="settings-modal"
        role="dialog"
        aria-modal="true"
        aria-label="Heliodon Studio Settings"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="settings-header">
          <div className="settings-title-group">
            <h2 className="settings-title">Studio Settings</h2>
            <span className="settings-subtitle">Preferences, key bindings, and imported study models</span>
          </div>
          <button
            type="button"
            className="btn-icon"
            onClick={onClose}
            aria-label="Close Settings"
            title="Close (Esc)"
          >
            <IconClose size={14} />
          </button>
        </div>

        <div className="folder-deck settings-deck">
          <div className="folder-tablist" role="tablist" aria-label="Settings sections">
            <button
              type="button"
              role="tab"
              aria-selected={tab === "general"}
              className="folder-tab"
              onClick={() => setTab("general")}
            >
              General
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === "shortcuts"}
              className="folder-tab"
              onClick={() => setTab("shortcuts")}
            >
              Shortcuts
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === "models"}
              className="folder-tab"
              onClick={() => setTab("models")}
            >
              Models
            </button>
          </div>

          <div className="folder-body settings-body">
            {tab === "general" && (
              <div className="settings-stack">
                <div className="settings-row">
                  <div className="settings-row-text">
                    <span className="settings-row-label">Studio Theme</span>
                    <span className="settings-row-desc">Plaster Cast neutral canvas value</span>
                  </div>
                  <div className="seg-group">
                    <button
                      type="button"
                      className={`seg-btn ${settings.theme === "dark_studio" ? "is-active" : ""}`}
                      onClick={() => onUpdateSettings({ theme: "dark_studio" })}
                    >
                      Dark Studio
                    </button>
                    <button
                      type="button"
                      className={`seg-btn ${settings.theme === "editorial_light" ? "is-active" : ""}`}
                      onClick={() => onUpdateSettings({ theme: "editorial_light" })}
                    >
                      Light Clay
                    </button>
                  </div>
                </div>

                <div className="settings-row">
                  <div className="settings-row-text">
                    <span className="settings-row-label">Startup Inspector Mode</span>
                    <span className="settings-row-desc">Default drawer complexity on launch</span>
                  </div>
                  <div className="seg-group">
                    <button
                      type="button"
                      className={`seg-btn ${settings.defaultMode === "simple" ? "is-active" : ""}`}
                      onClick={() => onUpdateSettings({ defaultMode: "simple" })}
                    >
                      Simple
                    </button>
                    <button
                      type="button"
                      className={`seg-btn ${settings.defaultMode === "advanced" ? "is-active" : ""}`}
                      onClick={() => onUpdateSettings({ defaultMode: "advanced" })}
                    >
                      Advanced
                    </button>
                  </div>
                </div>

                <label className="settings-toggle-row">
                  <div className="settings-row-text">
                    <span className="settings-row-label">Keep Light Gizmos Always Visible</span>
                    <span className="settings-row-desc">
                      Stay visible when pointer leaves the canvas (toggle with G)
                    </span>
                  </div>
                  <input
                    type="checkbox"
                    checked={settings.gizmosAlwaysVisible}
                    onChange={(e) => onUpdateSettings({ gizmosAlwaysVisible: e.target.checked })}
                  />
                </label>

                <label className="settings-toggle-row">
                  <div className="settings-row-text">
                    <span className="settings-row-label">Invert Mouse Orbit (Horizontal)</span>
                    <span className="settings-row-desc">
                      Reverse left/right camera drag direction
                    </span>
                  </div>
                  <input
                    type="checkbox"
                    checked={settings.invertOrbitX}
                    onChange={(e) => onUpdateSettings({ invertOrbitX: e.target.checked })}
                  />
                </label>

                <div className="settings-row settings-row-col">
                  <ScrubSlider
                    label="Default Compact Opacity"
                    value={Math.round(settings.compactOpacity * 100)}
                    min={25}
                    max={100}
                    step={1}
                    defaultValue={85}
                    unit="%"
                    onChange={(v) => onUpdateSettings({ compactOpacity: Number((v / 100).toFixed(2)) })}
                  />
                </div>

                <label className="settings-toggle-row">
                  <div className="settings-row-text">
                    <span className="settings-row-label">Krita Live Session Sync</span>
                    <span className="settings-row-desc">
                      Opt-in atomic write to %APPDATA%\Heliodon\session.json
                    </span>
                  </div>
                  <input
                    type="checkbox"
                    checked={settings.liveSyncEnabled}
                    onChange={(e) => onUpdateSettings({ liveSyncEnabled: e.target.checked })}
                  />
                </label>

                <div className="settings-row">
                  <div className="settings-row-text">
                    <span className="settings-row-label">Render Quality Preset</span>
                    <span className="settings-row-desc">
                      High Quality: 4x MSAA, 2048px shadows, full-res drag · High Performance: 1x MSAA, 1024px shadows, adaptive drag
                    </span>
                  </div>
                  <div className="seg-group">
                    <button
                      type="button"
                      className={`seg-btn ${settings.qualityPreset === "high_quality" ? "is-active" : ""}`}
                      onClick={() =>
                        onUpdateSettings({
                          qualityPreset: "high_quality",
                          lowMemoryMode: false,
                          renderResolutionCap: 1920,
                        })
                      }
                    >
                      High Quality
                    </button>
                    <button
                      type="button"
                      className={`seg-btn ${settings.qualityPreset === "high_performance" ? "is-active" : ""}`}
                      onClick={() =>
                        onUpdateSettings({
                          qualityPreset: "high_performance",
                          lowMemoryMode: true,
                          renderResolutionCap: 1280,
                        })
                      }
                    >
                      High Performance
                    </button>
                  </div>
                </div>

                <div className="settings-row">
                  <div className="settings-row-text">
                    <span className="settings-row-label">Viewport Resolution Cap</span>
                    <span className="settings-row-desc">
                      Max render edge (aspect-preserving); lower uses less RAM/GPU
                    </span>
                  </div>
                  <div className="seg-group">
                    {RESOLUTION_CAP_OPTIONS.map((opt) => (
                      <button
                        key={opt.value}
                        type="button"
                        className={`seg-btn ${settings.renderResolutionCap === opt.value ? "is-active" : ""}`}
                        onClick={() => onUpdateSettings({ renderResolutionCap: opt.value })}
                      >
                        {opt.label}
                      </button>
                    ))}
                  </div>
                </div>

                <label className="settings-toggle-row">
                  <div className="settings-row-text">
                    <span className="settings-row-label">Low-Memory Mode (Disable 4x MSAA)</span>
                    <span className="settings-row-desc">
                      Disables 4x MSAA to cut GPU/shared RAM on laptops &amp; iGPUs
                    </span>
                  </div>
                  <input
                    type="checkbox"
                    checked={settings.lowMemoryMode}
                    onChange={(e) => onUpdateSettings({ lowMemoryMode: e.target.checked })}
                  />
                </label>

                <div className="settings-danger-zone">
                  <div className="settings-row-text">
                    <span className="settings-row-label">Reset Entire Scene</span>
                    <span className="settings-row-desc">
                      Restores lights, camera, clay, and value study to defaults
                    </span>
                  </div>
                  {confirmSceneReset ? (
                    <div className="row gap-sm">
                      <button
                        type="button"
                        className="btn-secondary"
                        onClick={() => setConfirmSceneReset(false)}
                      >
                        Cancel
                      </button>
                      <button
                        type="button"
                        className="btn-danger"
                        onClick={() => {
                          onResetAllScene();
                          setConfirmSceneReset(false);
                        }}
                      >
                        Confirm Reset
                      </button>
                    </div>
                  ) : (
                    <button
                      type="button"
                      className="btn-secondary"
                      onClick={() => setConfirmSceneReset(true)}
                    >
                      <IconReset size={13} />
                      <span>Reset Scene</span>
                    </button>
                  )}
                </div>
              </div>
            )}

            {tab === "shortcuts" && (
              <div className="settings-stack">
                <div className="settings-toolbar">
                  <span className="settings-row-desc">
                    Click any keybind to record a new combination. Press Esc to cancel.
                  </span>
                  <button type="button" className="btn-secondary btn-xs" onClick={onResetShortcuts}>
                    <IconReset size={12} />
                    <span>Reset Defaults</span>
                  </button>
                </div>

                <div className="shortcut-list">
                  {SHORTCUT_META.map((meta) => {
                    const binding = settings.shortcuts[meta.action];
                    const conflictAction = findShortcutConflict(
                      settings.shortcuts,
                      meta.action,
                      binding
                    );
                    const conflictLabel = conflictAction
                      ? SHORTCUT_META.find((m) => m.action === conflictAction)?.label ?? conflictAction
                      : null;
                    const isRecording = recordingAction === meta.action;
                    return (
                      <div key={meta.action} className="shortcut-row">
                        <div className="shortcut-meta">
                          <span className="shortcut-label">{meta.label}</span>
                          {conflictLabel && (
                            <span className="shortcut-conflict">Conflicts with {conflictLabel}</span>
                          )}
                        </div>
                        <button
                          type="button"
                          className={`shortcut-keycap tnum ${isRecording ? "is-recording" : ""}`}
                          onClick={() =>
                            setRecordingAction(isRecording ? null : meta.action)
                          }
                        >
                          {isRecording ? "Press key..." : binding}
                        </button>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}

            {tab === "models" && (
              <div className="settings-stack">
                <label className="settings-toggle-row">
                  <div className="settings-row-text">
                    <span className="settings-row-label">Auto-Optimize High-Poly Models</span>
                    <span className="settings-row-desc">
                      Welds vertices and simplifies dense imported meshes (FBX / GLB / OBJ)
                    </span>
                  </div>
                  <input
                    type="checkbox"
                    checked={settings.autoOptimizeModels}
                    onChange={(e) => onUpdateSettings({ autoOptimizeModels: e.target.checked })}
                  />
                </label>

                <div className="settings-row">
                  <div className="settings-row-text">
                    <span className="settings-row-label">Max Triangle Budget</span>
                    <span className="settings-row-desc">Target cap when optimizing imports</span>
                  </div>
                  <div className="seg-group">
                    {BUDGET_OPTIONS.map((budget) => (
                      <button
                        key={budget}
                        type="button"
                        disabled={!settings.autoOptimizeModels}
                        className={`seg-btn tnum ${settings.maxModelTris === budget ? "is-active" : ""}`}
                        onClick={() => onUpdateSettings({ maxModelTris: budget })}
                      >
                        {budget / 1000}k
                      </button>
                    ))}
                  </div>
                </div>

                <div className="settings-models-section">
                  <div className="settings-row-label">Imported Library ({userModels.length})</div>
                  {userModels.length === 0 ? (
                    <div className="settings-empty">
                      No custom models imported yet. Import .fbx, .glb, .gltf, or .obj from the top bar or Models tab.
                    </div>
                  ) : (
                    <div className="user-models-list">
                      {userModels.map((model) => {
                        const isActive = activeAssetId === model.assetId;
                        return (
                          <div
                            key={model.assetId}
                            className={`user-model-row ${isActive ? "is-active" : ""}`}
                          >
                            <div className="user-model-info">
                              <span className="user-model-name">{model.filename}</span>
                              <span className="user-model-id tnum">{model.assetId}</span>
                            </div>
                            <div className="row gap-xs">
                              <button
                                type="button"
                                className={`btn-xs ${isActive ? "btn-primary-soft" : "btn-secondary"}`}
                                onClick={() => onLoadAsset(model.assetId)}
                              >
                                {isActive ? "Loaded" : "Load"}
                              </button>
                              {confirmDeleteModelId === model.assetId ? (
                                <>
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
                                </>
                              ) : (
                                <button
                                  type="button"
                                  className="btn-icon btn-xs"
                                  title="Delete imported model"
                                  aria-label={`Delete ${model.filename}`}
                                  onClick={() => setConfirmDeleteModelId(model.assetId)}
                                >
                                  <IconTrash size={12} />
                                </button>
                              )}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};

export const SettingsModal = React.memo(SettingsModalInner);
