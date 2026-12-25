import React, { useState } from "react";
import { middleTruncate } from "../lib/uiHelpers";
import {
  HAND_PRESETS,
  PROP_MODELS,
  type CustomHandPoseSummary,
  type HandFingerIndex,
  type HandPartSelection,
  type HandPoseState,
  type HandPresetId,
} from "../types/heliodon";
import { HandPartMatrix } from "./HandPartMatrix";
import { IconChevronDown, IconChevronRight, IconReset, IconTrash } from "./Icons";
import { ScrubSlider } from "./ScrubSlider";

export type HandRigSubTab = "macros" | "fingers";
export type HoldingPropOption = "none" | "prop_pen" | "prop_sphere" | "prop_cup";

interface HandPoseSectionProps {
  variant: "simple" | "advanced";
  handPose: HandPoseState;
  selectedPart: HandPartSelection;
  subTab?: HandRigSubTab;
  activePropId?: HoldingPropOption;
  customPoses?: CustomHandPoseSummary[];
  onSubTabChange?: (tab: HandRigSubTab) => void;
  onSelectPart: (part: HandPartSelection) => void;
  onSetParam: (param: string, value: number, finger?: HandFingerIndex | null) => void;
  onApplyPreset: (presetId: HandPresetId) => void;
  onResetPose: () => void;
  onGestureStart: () => void;
  onGestureEnd: () => void;
  onSelectHoldingProp?: (propId: HoldingPropOption) => void;
  onSaveCustomPose?: (name: string) => void;
  onApplyCustomPose?: (pose: HandPoseState, name: string) => void;
  onDeleteCustomPose?: (poseId: string) => void;
}

const FINGER_NAMES: Readonly<Record<HandFingerIndex, string>> = {
  0: "Thumb",
  1: "Index",
  2: "Middle",
  3: "Ring",
  4: "Pinky",
};

const HandPoseSectionInner: React.FC<HandPoseSectionProps> = ({
  variant,
  handPose,
  selectedPart,
  subTab: controlledSubTab,
  activePropId = "none",
  customPoses = [],
  onSubTabChange,
  onSelectPart,
  onSetParam,
  onApplyPreset,
  onResetPose,
  onGestureStart,
  onGestureEnd,
  onSelectHoldingProp,
  onSaveCustomPose,
  onApplyCustomPose,
  onDeleteCustomPose,
}) => {
  const [internalSubTab, setInternalSubTab] = useState<HandRigSubTab>("macros");
  const subTab = controlledSubTab ?? internalSubTab;
  const setSubTab = onSubTabChange ?? setInternalSubTab;
  const [jointsOpen, setJointsOpen] = useState(false);
  const [customPoseName, setCustomPoseName] = useState("");
  const [customPoseSearch, setCustomPoseSearch] = useState("");

  const limits = handPose.anatomical_limits;
  const activeFingerIdx: HandFingerIndex | null =
    selectedPart === "wrist" ? null : selectedPart;
  const activeFinger = activeFingerIdx !== null ? handPose.fingers[activeFingerIdx] : null;

  const renderMirrorAndReset = () => (
    <div className="row-inline">
      <div className="seg-group" role="group" aria-label="Hand Laterality">
        <button
          type="button"
          className={`seg-btn ${handPose.mirror_left ? "is-active" : ""}`}
          aria-pressed={handPose.mirror_left}
          onClick={() => onSetParam("mirror_left", 1)}
        >
          L
        </button>
        <button
          type="button"
          className={`seg-btn ${!handPose.mirror_left ? "is-active" : ""}`}
          aria-pressed={!handPose.mirror_left}
          onClick={() => onSetParam("mirror_left", 0)}
        >
          R
        </button>
      </div>
      <button
        type="button"
        className="mini-toggle"
        title="Reset Hand Pose"
        aria-label="Reset Hand Pose"
        onClick={onResetPose}
      >
        <IconReset size={11} />
      </button>
    </div>
  );

  const renderPresetsGrid = () => (
    <div className="hand-preset-grid" role="group" aria-label="Hand Pose Presets">
      {HAND_PRESETS.map((p) => (
        <button
          key={p.id}
          type="button"
          className="option-btn hand-preset-btn"
          onClick={() => onApplyPreset(p.id)}
        >
          {p.label}
        </button>
      ))}
    </div>
  );

  const renderMacroSliders = (includeRoll: boolean) => (
    <>
      <ScrubSlider
        label="Curl"
        value={Math.round(handPose.curl * 100)}
        min={limits ? 0 : -120}
        max={limits ? 100 : 180}
        step={1}
        defaultValue={0}
        unit="%"
        highlight
        onDragStart={onGestureStart}
        onDragEnd={onGestureEnd}
        onChange={(pct) => onSetParam("curl", pct / 100)}
      />
      <ScrubSlider
        label="Spread"
        value={Math.round(handPose.spread * 100)}
        min={limits ? -100 : -200}
        max={limits ? 100 : 200}
        step={1}
        defaultValue={0}
        unit="%"
        onDragStart={onGestureStart}
        onDragEnd={onGestureEnd}
        onChange={(pct) => onSetParam("spread", pct / 100)}
      />
      <ScrubSlider
        label="Thumb Opp."
        value={Math.round(handPose.thumb_opposition * 100)}
        min={limits ? 0 : -100}
        max={limits ? 100 : 180}
        step={1}
        defaultValue={0}
        unit="%"
        onDragStart={onGestureStart}
        onDragEnd={onGestureEnd}
        onChange={(pct) => onSetParam("thumb_opposition", pct / 100)}
      />
      <ScrubSlider
        label="Palm Cup"
        value={Math.round(handPose.palm_cup * 100)}
        min={limits ? 0 : -100}
        max={limits ? 100 : 180}
        step={1}
        defaultValue={0}
        unit="%"
        onDragStart={onGestureStart}
        onDragEnd={onGestureEnd}
        onChange={(pct) => onSetParam("palm_cup", pct / 100)}
      />
      <ScrubSlider
        label="Wrist Tilt"
        value={handPose.wrist_tilt}
        min={limits ? -75 : -175}
        max={limits ? 75 : 175}
        step={1}
        defaultValue={0}
        unit="°"
        onDragStart={onGestureStart}
        onDragEnd={onGestureEnd}
        onChange={(v) => onSetParam("wrist_tilt", v)}
      />
      <ScrubSlider
        label="Wrist Turn"
        value={handPose.wrist_turn}
        min={limits ? -30 : -175}
        max={limits ? 30 : 175}
        step={1}
        defaultValue={0}
        unit="°"
        onDragStart={onGestureStart}
        onDragEnd={onGestureEnd}
        onChange={(v) => onSetParam("wrist_turn", v)}
      />
      {includeRoll && (
        <ScrubSlider
          label="Wrist Roll"
          value={handPose.wrist_roll}
          min={limits ? -90 : -175}
          max={limits ? 90 : 175}
          step={1}
          defaultValue={0}
          unit="°"
          onDragStart={onGestureStart}
          onDragEnd={onGestureEnd}
          onChange={(v) => onSetParam("wrist_roll", v)}
        />
      )}
    </>
  );

  if (variant === "simple") {
    return (
      <section className="inspector-section" aria-label="Hand Pose Controls">
        <div className="section-row-between">
          <h2 className="section-label">Hand Pose</h2>
          {renderMirrorAndReset()}
        </div>
        {renderPresetsGrid()}
        {renderMacroSliders(false)}
      </section>
    );
  }

  return (
    <section className="inspector-section" aria-label="Hand Rig Controls">
      <div className="section-row-between">
        <h2 className="section-label">Hand Rig</h2>
        {renderMirrorAndReset()}
      </div>

      {renderPresetsGrid()}

      <div className="seg-group full-width" role="tablist" aria-label="Hand Rig Mode">
        <button
          type="button"
          role="tab"
          aria-selected={subTab === "macros"}
          className={`seg-btn ${subTab === "macros" ? "is-active" : ""}`}
          onClick={() => setSubTab("macros")}
        >
          Macros
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={subTab === "fingers"}
          className={`seg-btn ${subTab === "fingers" ? "is-active" : ""}`}
          onClick={() => setSubTab("fingers")}
        >
          Fingers
        </button>
      </div>

      {subTab === "macros" ? (
        renderMacroSliders(true)
      ) : (
        <>
          <HandPartMatrix
            handPose={handPose}
            selectedPart={selectedPart}
            onSelectPart={onSelectPart}
            onTogglePin={(fi) =>
              onSetParam("pinned", handPose.fingers[fi].pinned ? 0 : 1, fi)
            }
          />

          {selectedPart === "wrist" ? (
            <>
              <div className="section-row-between">
                <span className="control-label">Selected: Wrist (0)</span>
              </div>
              <ScrubSlider
                label="Wrist Tilt"
                value={handPose.wrist_tilt}
                min={limits ? -75 : -175}
                max={limits ? 75 : 175}
                step={1}
                defaultValue={0}
                unit="°"
                onDragStart={onGestureStart}
                onDragEnd={onGestureEnd}
                onChange={(v) => onSetParam("wrist_tilt", v)}
              />
              <ScrubSlider
                label="Wrist Turn"
                value={handPose.wrist_turn}
                min={limits ? -30 : -175}
                max={limits ? 30 : 175}
                step={1}
                defaultValue={0}
                unit="°"
                onDragStart={onGestureStart}
                onDragEnd={onGestureEnd}
                onChange={(v) => onSetParam("wrist_turn", v)}
              />
              <ScrubSlider
                label="Wrist Roll"
                value={handPose.wrist_roll}
                min={limits ? -90 : -175}
                max={limits ? 90 : 175}
                step={1}
                defaultValue={0}
                unit="°"
                onDragStart={onGestureStart}
                onDragEnd={onGestureEnd}
                onChange={(v) => onSetParam("wrist_roll", v)}
              />
            </>
          ) : (
            activeFingerIdx !== null &&
            activeFinger !== null && (
              <>
                <div className="section-row-between">
                  <span className="control-label">
                    {FINGER_NAMES[activeFingerIdx]} ({activeFingerIdx + 1})
                  </span>
                  <button
                    type="button"
                    className={`mini-toggle ${activeFinger.pinned ? "is-active" : ""}`}
                    aria-pressed={activeFinger.pinned}
                    title="Lock finger against Simple macro changes"
                    onClick={() =>
                      onSetParam("pinned", activeFinger.pinned ? 0 : 1, activeFingerIdx)
                    }
                  >
                    {activeFinger.pinned ? "Pinned" : "Pin"}
                  </button>
                </div>

                <ScrubSlider
                  label="Curl"
                  value={Math.round(activeFinger.curl * 100)}
                  min={limits ? -100 : -200}
                  max={limits ? 120 : 200}
                  step={1}
                  defaultValue={0}
                  unit="%"
                  highlight
                  onDragStart={onGestureStart}
                  onDragEnd={onGestureEnd}
                  onChange={(pct) => onSetParam("curl", pct / 100, activeFingerIdx)}
                />
                <ScrubSlider
                  label={activeFingerIdx === 0 ? "CMC Spread" : "Splay"}
                  value={activeFinger.splay}
                  min={limits ? (activeFingerIdx === 0 ? -25 : -20) : -175}
                  max={limits ? (activeFingerIdx === 0 ? 25 : 20) : 175}
                  step={1}
                  defaultValue={0}
                  unit="°"
                  onDragStart={onGestureStart}
                  onDragEnd={onGestureEnd}
                  onChange={(v) => onSetParam("splay", v, activeFingerIdx)}
                />
                <ScrubSlider
                  label={activeFingerIdx === 0 ? "Pronation" : "Twist"}
                  value={activeFinger.twist}
                  min={limits ? (activeFingerIdx === 0 ? -25 : -12) : -175}
                  max={limits ? (activeFingerIdx === 0 ? 30 : 12) : 175}
                  step={1}
                  defaultValue={0}
                  unit="°"
                  onDragStart={onGestureStart}
                  onDragEnd={onGestureEnd}
                  onChange={(v) => onSetParam("twist", v, activeFingerIdx)}
                />

                <div className="accordion-group">
                  <button
                    type="button"
                    className="accordion-trigger"
                    aria-expanded={jointsOpen}
                    onClick={() => setJointsOpen((v) => !v)}
                  >
                    <span className="accordion-left">
                      {jointsOpen ? (
                        <IconChevronDown size={13} />
                      ) : (
                        <IconChevronRight size={13} />
                      )}
                      <span>
                        {activeFingerIdx === 0
                          ? "CMC / MCP / IP Joints"
                          : "MCP / PIP / DIP Joints"}
                      </span>
                    </span>
                    <span className="accordion-meta tnum">
                      {activeFingerIdx === 0
                        ? `${Math.round(activeFinger.mcp_deg)}°/${Math.round(activeFinger.pip_deg)}°/${Math.round(activeFinger.dip_deg)}°`
                        : `${Math.round(activeFinger.mcp_deg)}°/${Math.round(activeFinger.pip_deg)}°`}
                    </span>
                  </button>
                  {jointsOpen && (
                    <div className="accordion-body">
                      <ScrubSlider
                        label={activeFingerIdx === 0 ? "CMC Lift" : "MCP"}
                        value={activeFinger.mcp_deg}
                        min={limits ? (activeFingerIdx === 0 ? -15 : -20) : -175}
                        max={limits ? (activeFingerIdx === 0 ? 38 : 95) : 175}
                        step={1}
                        defaultValue={0}
                        unit="°"
                        onDragStart={onGestureStart}
                        onDragEnd={onGestureEnd}
                        onChange={(v) => onSetParam("mcp_deg", v, activeFingerIdx)}
                      />
                      <ScrubSlider
                        label={activeFingerIdx === 0 ? "MCP" : "PIP"}
                        value={activeFinger.pip_deg}
                        min={limits ? (activeFingerIdx === 0 ? -15 : 0) : -175}
                        max={limits ? (activeFingerIdx === 0 ? 55 : 110) : 175}
                        step={1}
                        defaultValue={0}
                        unit="°"
                        onDragStart={onGestureStart}
                        onDragEnd={onGestureEnd}
                        onChange={(v) => onSetParam("pip_deg", v, activeFingerIdx)}
                      />
                      <ScrubSlider
                        label={activeFingerIdx === 0 ? "IP" : "DIP"}
                        value={activeFinger.dip_deg}
                        min={limits ? (activeFingerIdx === 0 ? -15 : -10) : -175}
                        max={limits ? (activeFingerIdx === 0 ? 70 : 85) : 175}
                        step={1}
                        defaultValue={0}
                        unit="°"
                        onDragStart={onGestureStart}
                        onDragEnd={onGestureEnd}
                        onChange={(v) => onSetParam("dip_deg", v, activeFingerIdx)}
                      />
                    </div>
                  )}
                </div>
              </>
            )
          )}

          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={handPose.anatomical_limits}
              onChange={(e) =>
                onSetParam("anatomical_limits", e.target.checked ? 1 : 0)
              }
            />
            <span>Anatomical Limits</span>
          </label>
        </>
      )}

      {onSelectHoldingProp && (
        <div className="hand-sub-divider">
          <div className="section-row-between">
            <span className="section-label">Holding Prop</span>
          </div>
          <div className="seg-group full-width" role="group" aria-label="Holding Prop">
            <button
              type="button"
              className={`seg-btn ${activePropId === "none" ? "is-active" : ""}`}
              onClick={() => onSelectHoldingProp("none")}
            >
              None
            </button>
            {PROP_MODELS.map((prop) => (
              <button
                key={prop.id}
                type="button"
                className={`seg-btn ${activePropId === prop.id ? "is-active" : ""}`}
                onClick={() => onSelectHoldingProp(prop.id)}
              >
                {prop.shortLabel}
              </button>
            ))}
          </div>
        </div>
      )}

      {onSaveCustomPose && onApplyCustomPose && onDeleteCustomPose && (
        <div className="hand-sub-divider">
          <div className="section-row-between">
            <span className="section-label">Custom Poses ({customPoses.length})</span>
          </div>
          <div className="row-inline">
            <input
              type="text"
              className="text-input"
              aria-label="Custom Hand Pose Name"
              placeholder="Pose name"
              value={customPoseName}
              onChange={(e) => setCustomPoseName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && customPoseName.trim()) {
                  onSaveCustomPose(customPoseName.trim());
                  setCustomPoseName("");
                }
              }}
            />
            <button
              type="button"
              className="btn-secondary btn-xs"
              disabled={!customPoseName.trim()}
              onClick={() => {
                if (!customPoseName.trim()) return;
                onSaveCustomPose(customPoseName.trim());
                setCustomPoseName("");
              }}
            >
              Save
            </button>
          </div>
          {customPoses.length >= 10 && (
            <input
              type="search"
              className="list-search-input"
              placeholder="Filter custom poses…"
              aria-label="Filter custom poses"
              value={customPoseSearch}
              onChange={(e) => setCustomPoseSearch(e.target.value)}
            />
          )}
          {customPoses.length > 0 && (
            <div className="custom-pose-list" role="list" aria-label="Saved Custom Hand Poses">
              {customPoses
                .filter((cp) =>
                  !customPoseSearch.trim()
                    ? true
                    : cp.name.toLowerCase().includes(customPoseSearch.trim().toLowerCase())
                )
                .map((cp) => (
                  <div key={cp.id} className="preset-row" role="listitem">
                    <button
                      type="button"
                      className="link-btn middle-truncate-label"
                      title={cp.name}
                      onClick={() => onApplyCustomPose(cp.pose, cp.name)}
                    >
                      {middleTruncate(cp.name, 22)}
                    </button>
                    <button
                      type="button"
                      className="mini-toggle"
                      aria-label={`Delete ${cp.name}`}
                      onClick={() => onDeleteCustomPose(cp.id)}
                    >
                      <IconTrash size={12} />
                    </button>
                  </div>
                ))}
            </div>
          )}
        </div>
      )}
    </section>
  );
};

export const HandPoseSection = React.memo(HandPoseSectionInner);
