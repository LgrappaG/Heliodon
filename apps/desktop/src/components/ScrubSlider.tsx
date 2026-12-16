import React, { useRef, useState } from "react";

interface ScrubSliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  unit?: string;
  decimals?: number;
  highlight?: boolean;
  compact?: boolean;
  onChange: (next: number) => void;
}

function quantize(val: number, min: number, max: number, step: number): number {
  const clamped = Math.max(min, Math.min(max, val));
  const inv = step > 0 ? Math.round((clamped - min) / step) * step + min : clamped;
  return Number(Math.max(min, Math.min(max, inv)).toFixed(6));
}

export const ScrubSlider: React.FC<ScrubSliderProps> = ({
  label,
  value,
  min,
  max,
  step,
  unit = "",
  decimals = 0,
  highlight = false,
  compact = false,
  onChange,
}) => {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{ active: boolean; moved: boolean; startX: number; startVal: number }>({
    active: false,
    moved: false,
    startX: 0,
    startVal: value,
  });
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");

  const span = max - min || 1;
  const pct = Math.max(0, Math.min(100, ((value - min) / span) * 100));

  const valueFromClientX = (clientX: number) => {
    const el = trackRef.current;
    if (!el) return value;
    const rect = el.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    return quantize(min + ratio * span, min, max, step);
  };

  const commitDraft = () => {
    const num = Number.parseFloat(draft.replace(",", "."));
    if (Number.isFinite(num)) {
      onChange(quantize(num, min, max, step));
    }
    setEditing(false);
  };

  return (
    <div
      ref={trackRef}
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      className={[
        "pro-scrub",
        compact ? "is-compact" : "",
        highlight ? "is-highlight" : "",
      ]
        .filter(Boolean)
        .join(" ")}
      onPointerDown={(e) => {
        if (editing || e.button !== 0) return;
        e.stopPropagation();
        e.currentTarget.setPointerCapture(e.pointerId);
        dragRef.current = {
          active: true,
          moved: false,
          startX: e.clientX,
          startVal: value,
        };
        if (!e.shiftKey) {
          onChange(valueFromClientX(e.clientX));
        }
      }}
      onPointerMove={(e) => {
        if (!dragRef.current.active) return;
        e.stopPropagation();
        const dx = e.clientX - dragRef.current.startX;
        if (Math.abs(dx) > 2) {
          dragRef.current.moved = true;
        }
        if (e.shiftKey) {
          const rect = trackRef.current?.getBoundingClientRect();
          const width = Math.max(80, rect?.width ?? 200);
          const fineDelta = (dx / width) * span * 0.2;
          onChange(quantize(dragRef.current.startVal + fineDelta, min, max, step));
        } else {
          onChange(valueFromClientX(e.clientX));
        }
      }}
      onPointerUp={(e) => {
        if (!dragRef.current.active) return;
        dragRef.current.active = false;
        if (e.currentTarget.hasPointerCapture(e.pointerId)) {
          e.currentTarget.releasePointerCapture(e.pointerId);
        }
      }}
      onKeyDown={(e) => {
        if (editing) return;
        const mult = e.shiftKey ? 10 : 1;
        if (e.key === "ArrowRight" || e.key === "ArrowUp") {
          e.preventDefault();
          onChange(quantize(value + step * mult, min, max, step));
        } else if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
          e.preventDefault();
          onChange(quantize(value - step * mult, min, max, step));
        } else if (e.key === "Enter" || e.key === "F2") {
          e.preventDefault();
          setDraft(value.toFixed(decimals));
          setEditing(true);
        }
      }}
    >
      <span className="pro-scrub-fill" style={{ width: `${pct}%` }} />
      <span className="pro-scrub-needle" style={{ left: `calc(${pct}% - 1px)` }} />
      <span className="pro-scrub-label">{label}</span>
      {editing ? (
        <input
          autoFocus
          type="text"
          className="pro-scrub-edit tnum"
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commitDraft}
          onPointerDown={(e) => e.stopPropagation()}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Enter") commitDraft();
            if (e.key === "Escape") setEditing(false);
          }}
        />
      ) : (
        <button
          type="button"
          className="pro-scrub-val tnum"
          title="Click to enter exact value"
          onPointerDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            setDraft(value.toFixed(decimals));
            setEditing(true);
          }}
        >
          {value.toFixed(decimals)}
          {unit}
        </button>
      )}
    </div>
  );
};
