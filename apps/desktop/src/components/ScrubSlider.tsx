import React, { useRef, useState } from "react";

interface ScrubSliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  defaultValue?: number;
  unit?: string;
  decimals?: number;
  highlight?: boolean;
  compact?: boolean;
  onChange: (next: number) => void;
  onDragStart?: () => void;
  onDragEnd?: () => void;
}

function quantize(val: number, min: number, max: number, step: number): number {
  const clamped = Math.max(min, Math.min(max, val));
  const inv = step > 0 ? Math.round((clamped - min) / step) * step + min : clamped;
  return Number(Math.max(min, Math.min(max, inv)).toFixed(6));
}

const ScrubSliderInner: React.FC<ScrubSliderProps> = ({
  label,
  value,
  min,
  max,
  step,
  defaultValue,
  unit = "",
  decimals = 0,
  highlight = false,
  compact = false,
  onChange,
  onDragStart,
  onDragEnd,
}) => {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const cancelEditRef = useRef(false);
  const dragRef = useRef<{
    active: boolean;
    moved: boolean;
    startX: number;
    lastX: number;
    startVal: number;
    accumVal: number;
    width: number;
  }>({
    active: false,
    moved: false,
    startX: 0,
    lastX: 0,
    startVal: value,
    accumVal: value,
    width: 200,
  });
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");

  const span = max - min || 1;
  const pct = Math.max(0, Math.min(100, ((value - min) / span) * 100));

  const commitDraft = () => {
    if (cancelEditRef.current) {
      cancelEditRef.current = false;
      setEditing(false);
      return;
    }
    const num = Number.parseFloat(draft.replace(",", "."));
    if (Number.isFinite(num)) {
      const next = quantize(num, min, max, step);
      if (next !== value) {
        onDragStart?.();
        onChange(next);
        onDragEnd?.();
      }
    }
    setEditing(false);
  };

  const resetToDefault = () => {
    if (defaultValue === undefined) return;
    const next = quantize(defaultValue, min, max, step);
    if (next !== value) {
      onDragStart?.();
      onChange(next);
      onDragEnd?.();
    }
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
      title={
        defaultValue !== undefined
          ? "Drag to adjust (Shift: fine, Double-click / Alt+Click: reset)"
          : "Drag to adjust (Shift: fine)"
      }
      className={[
        "pro-scrub",
        compact ? "is-compact" : "",
        highlight ? "is-highlight" : "",
      ]
        .filter(Boolean)
        .join(" ")}
      onDoubleClick={(e) => {
        if (editing || defaultValue === undefined) return;
        e.stopPropagation();
        resetToDefault();
      }}
      onPointerDown={(e) => {
        if (editing || e.button !== 0) return;
        e.stopPropagation();
        if (e.altKey && defaultValue !== undefined) {
          e.preventDefault();
          resetToDefault();
          return;
        }
        e.currentTarget.setPointerCapture(e.pointerId);
        onDragStart?.();
        const rect = trackRef.current?.getBoundingClientRect();
        dragRef.current = {
          active: true,
          moved: false,
          startX: e.clientX,
          lastX: e.clientX,
          startVal: value,
          accumVal: value,
          width: Math.max(80, rect?.width ?? 200),
        };
      }}
      onPointerMove={(e) => {
        if (!dragRef.current.active) return;
        e.stopPropagation();
        const dx = e.clientX - dragRef.current.lastX;
        if (dx === 0) return;
        dragRef.current.lastX = e.clientX;
        if (Math.abs(e.clientX - dragRef.current.startX) > 2) {
          dragRef.current.moved = true;
        }
        const mult = e.shiftKey ? 0.2 : 1.0;
        const delta = (dx / dragRef.current.width) * span * mult;
        dragRef.current.accumVal = Math.max(
          min,
          Math.min(max, dragRef.current.accumVal + delta)
        );
        const next = quantize(dragRef.current.accumVal, min, max, step);
        if (next !== value) {
          onChange(next);
        }
      }}
      onPointerUp={(e) => {
        if (!dragRef.current.active) return;
        dragRef.current.active = false;
        if (e.currentTarget.hasPointerCapture(e.pointerId)) {
          e.currentTarget.releasePointerCapture(e.pointerId);
        }
        onDragEnd?.();
      }}
      onPointerCancel={(e) => {
        if (!dragRef.current.active) return;
        dragRef.current.active = false;
        if (e.currentTarget.hasPointerCapture(e.pointerId)) {
          e.currentTarget.releasePointerCapture(e.pointerId);
        }
        onDragEnd?.();
      }}
      onWheel={(e) => {
        if (editing || document.activeElement !== e.currentTarget) return;
        e.preventDefault();
        e.stopPropagation();
        const dir = e.deltaY < 0 ? 1 : -1;
        const mult = e.shiftKey ? 0.2 : 1;
        const next = quantize(value + dir * step * mult, min, max, step);
        if (next !== value) {
          onChange(next);
        }
      }}
      onKeyDown={(e) => {
        if (dragRef.current.active && e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          dragRef.current.active = false;
          onChange(dragRef.current.startVal);
          onDragEnd?.();
          return;
        }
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
          cancelEditRef.current = false;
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
            if (e.key === "Escape") {
              cancelEditRef.current = true;
              setEditing(false);
            }
          }}
        />
      ) : (
        <button
          type="button"
          className="pro-scrub-val tnum"
          title="Click to enter exact value"
          onPointerDown={(e) => e.stopPropagation()}
          onDoubleClick={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            cancelEditRef.current = false;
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

export const ScrubSlider = React.memo(ScrubSliderInner);
