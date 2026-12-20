import React from "react";
import type { HandFingerIndex, HandPartSelection, HandPoseState } from "../types/heliodon";
import { IconLock, IconUnlock } from "./Icons";

interface HandPartMatrixProps {
  handPose: HandPoseState;
  selectedPart: HandPartSelection;
  onSelectPart: (part: HandPartSelection) => void;
  onTogglePin: (finger: HandFingerIndex) => void;
}

const FINGER_CASCADE: readonly number[] = [0.75, 0.94, 0.98, 1.02, 1.06];

const FINGER_CHANNELS: ReadonlyArray<{
  id: HandFingerIndex;
  hotkey: string;
  label: string;
}> = [
  { id: 0, hotkey: "1", label: "Thumb" },
  { id: 1, hotkey: "2", label: "Index" },
  { id: 2, hotkey: "3", label: "Middle" },
  { id: 3, hotkey: "4", label: "Ring" },
  { id: 4, hotkey: "5", label: "Pinky" },
];

const HandPartMatrixInner: React.FC<HandPartMatrixProps> = ({
  handPose,
  selectedPart,
  onSelectPart,
  onTogglePin,
}) => {
  const wristSelected = selectedPart === "wrist";

  return (
    <div
      className="hand-matrix"
      role="group"
      aria-label="Hand Articulation Channels (0 Wrist, 1-5 Fingers)"
    >
      <div className={`hand-matrix-row ${wristSelected ? "is-selected" : ""}`}>
        <button
          type="button"
          className="hand-matrix-select"
          aria-pressed={wristSelected}
          aria-label="Select Wrist (Hotkey 0)"
          onClick={() => onSelectPart("wrist")}
        >
          <span className="hand-matrix-key tnum">0</span>
          <span className="hand-matrix-name">Wrist</span>
          <span className="hand-matrix-wrist-meta tnum">
            {Math.round(handPose.wrist_tilt)}° / {Math.round(handPose.wrist_turn)}° /{" "}
            {Math.round(handPose.wrist_roll)}°
          </span>
        </button>
        <span className="hand-matrix-pin-spacer" aria-hidden="true" />
      </div>

      {FINGER_CHANNELS.map((ch) => {
        const finger = handPose.fingers[ch.id];
        const isSelected = selectedPart === ch.id;
        const effectiveRaw = finger.pinned
          ? finger.curl
          : handPose.curl * FINGER_CASCADE[ch.id] + finger.curl;
        const effectivePct = Math.round(effectiveRaw * 100);
        const barFillPct = Math.max(0, Math.min(100, effectivePct));

        return (
          <div
            key={ch.id}
            className={`hand-matrix-row ${isSelected ? "is-selected" : ""}`}
          >
            <button
              type="button"
              className="hand-matrix-select"
              aria-pressed={isSelected}
              aria-label={`Select ${ch.label} (Hotkey ${ch.hotkey})`}
              onClick={() => onSelectPart(ch.id)}
            >
              <span className="hand-matrix-key tnum">{ch.hotkey}</span>
              <span className="hand-matrix-name">{ch.label}</span>
              <span className="hand-matrix-meter" aria-hidden="true">
                <span className="hand-matrix-bar">
                  <span
                    className="hand-matrix-bar-fill"
                    style={{ width: `${barFillPct}%` }}
                  />
                </span>
                <span className="hand-matrix-val tnum">{effectivePct}%</span>
              </span>
            </button>

            <button
              type="button"
              className={`hand-matrix-pin ${finger.pinned ? "is-pinned" : ""}`}
              aria-pressed={finger.pinned}
              aria-label={`${finger.pinned ? "Unpin" : "Pin"} ${ch.label}`}
              title={
                finger.pinned
                  ? `${ch.label} locked against Simple macros (click to unlock)`
                  : `Lock ${ch.label} against Simple macros`
              }
              onClick={(e) => {
                e.stopPropagation();
                onTogglePin(ch.id);
              }}
            >
              {finger.pinned ? <IconLock size={11} /> : <IconUnlock size={11} />}
            </button>
          </div>
        );
      })}
    </div>
  );
};

export const HandPartMatrix = React.memo(HandPartMatrixInner);
