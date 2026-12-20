import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  hexToRgb255,
  hsvToRgb255,
  rgb255ToHex,
  rgbToHsv,
} from "../lib/colorUtils";
import { IconEyedropper } from "./Icons";

interface ColorSwatchInputProps {
  value: string;
  onChange: (hex: string) => void;
  ariaLabel: string;
  compact?: boolean;
  onDragStart?: () => void;
  onDragEnd?: () => void;
}

interface EyeDropperInstance {
  open: () => Promise<{ sRGBHex: string }>;
}

type WindowWithEyeDropper = Window & {
  EyeDropper?: new () => EyeDropperInstance;
};

const STUDIO_GEL_SWATCHES = [
  { label: "Tungsten 3200K", hex: "#FFB46B" },
  { label: "Daylight 5600K", hex: "#FFF1E0" },
  { label: "North Sky 7500K", hex: "#B8D4F5" },
  { label: "Prussian Rim", hex: "#3A748A" },
  { label: "Terracotta Clay", hex: "#C97A5C" },
  { label: "Plaster Neutral", hex: "#C4B9AD" },
] as const;

const POPOVER_W = 232;
const POPOVER_H = 266;

const ColorSwatchInputInner: React.FC<ColorSwatchInputProps> = ({
  value,
  onChange,
  ariaLabel,
  compact = false,
  onDragStart,
  onDragEnd,
}) => {
  const dragActiveRef = useRef(false);
  const normalized = /^#[0-9a-fA-F]{6}$/.test(value) ? value.toUpperCase() : "#FFFFFF";
  const [r255, g255, b255] = hexToRgb255(normalized);

  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const popoverRef = useRef<HTMLDivElement | null>(null);
  const svRef = useRef<HTMLDivElement | null>(null);
  const hueRef = useRef<HTMLDivElement | null>(null);

  const [open, setOpen] = useState(false);
  const [hsv, setHsv] = useState<[number, number, number]>(() => rgbToHsv(r255, g255, b255));
  const [hexDraft, setHexDraft] = useState(normalized);
  const [coords, setCoords] = useState<{ left: number; top: number }>({ left: 16, top: 16 });

  const lastEmittedRef = useRef<string>(normalized);
  useEffect(() => {
    setHexDraft(normalized);
    if (normalized !== lastEmittedRef.current) {
      lastEmittedRef.current = normalized;
      setHsv((prev) => {
        const next = rgbToHsv(r255, g255, b255);
        // Keep previous hue when picking pure grayscale so slider doesn't jump to 0
        return next[1] < 1e-4 ? [prev[0], next[1], next[2]] : next;
      });
    }
  }, [normalized, r255, g255, b255]);

  const emitHsv = useCallback(
    (nextH: number, nextS: number, nextV: number) => {
      const clamped: [number, number, number] = [
        ((nextH % 360) + 360) % 360,
        Math.max(0, Math.min(1, nextS)),
        Math.max(0, Math.min(1, nextV)),
      ];
      setHsv(clamped);
      const [nr, ng, nb] = hsvToRgb255(clamped[0], clamped[1], clamped[2]);
      const nextHex = rgb255ToHex(nr, ng, nb);
      lastEmittedRef.current = nextHex;
      setHexDraft(nextHex);
      onChange(nextHex);
    },
    [onChange]
  );

  const updatePopoverPosition = useCallback(() => {
    const el = triggerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const margin = 10;
    const preferLeft = rect.right - POPOVER_W;
    const left = Math.max(margin, Math.min(window.innerWidth - POPOVER_W - margin, preferLeft));
    const spaceBelow = window.innerHeight - rect.bottom - margin;
    const top =
      spaceBelow >= POPOVER_H
        ? rect.bottom + 6
        : Math.max(margin, rect.top - POPOVER_H - 6);
    setCoords({ left, top });
  }, []);

  useLayoutEffect(() => {
    if (!open) return;
    updatePopoverPosition();
  }, [open, updatePopoverPosition]);

  useEffect(() => {
    if (!open) return;
    const onOutside = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (triggerRef.current?.contains(target) || popoverRef.current?.contains(target)) {
        return;
      }
      setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setOpen(false);
      }
    };
    const onResize = () => updatePopoverPosition();
    window.addEventListener("pointerdown", onOutside, true);
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", onResize, true);
    return () => {
      window.removeEventListener("pointerdown", onOutside, true);
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onResize, true);
    };
  }, [open, updatePopoverPosition]);

  const pickSvAt = (clientX: number, clientY: number) => {
    const box = svRef.current?.getBoundingClientRect();
    if (!box) return;
    const s = Math.max(0, Math.min(1, (clientX - box.left) / Math.max(1, box.width)));
    const v = Math.max(0, Math.min(1, 1 - (clientY - box.top) / Math.max(1, box.height)));
    emitHsv(hsv[0], s, v);
  };

  const pickHueAt = (clientX: number) => {
    const box = hueRef.current?.getBoundingClientRect();
    if (!box) return;
    const ratio = Math.max(0, Math.min(1, (clientX - box.left) / Math.max(1, box.width)));
    emitHsv(ratio * 360, hsv[1], hsv[2]);
  };

  const commitHexDraft = (raw: string) => {
    const clean = raw.trim().replace(/^#/, "");
    if (/^[0-9a-fA-F]{6}$/.test(clean)) {
      const next = `#${clean.toUpperCase()}`;
      const [nr, ng, nb] = hexToRgb255(next);
      lastEmittedRef.current = next;
      setHsv(rgbToHsv(nr, ng, nb));
      setHexDraft(next);
      onChange(next);
    } else {
      setHexDraft(normalized);
    }
  };

  const handleRgbChannel = (idx: 0 | 1 | 2, rawVal: string) => {
    const parsed = Number.parseInt(rawVal, 10);
    if (!Number.isFinite(parsed)) return;
    const clamped = Math.max(0, Math.min(255, parsed));
    const next: [number, number, number] = [r255, g255, b255];
    next[idx] = clamped;
    const nextHex = rgb255ToHex(next[0], next[1], next[2]);
    lastEmittedRef.current = nextHex;
    setHsv(rgbToHsv(next[0], next[1], next[2]));
    setHexDraft(nextHex);
    onChange(nextHex);
  };

  const eyeDropperCtor =
    typeof window !== "undefined" ? (window as WindowWithEyeDropper).EyeDropper : undefined;

  const handleScreenEyedropper = async () => {
    if (!eyeDropperCtor) return;
    try {
      const picker = new eyeDropperCtor();
      const res = await picker.open();
      if (/^#[0-9a-fA-F]{6}$/.test(res.sRGBHex)) {
        const next = res.sRGBHex.toUpperCase();
        const [nr, ng, nb] = hexToRgb255(next);
        lastEmittedRef.current = next;
        setHsv(rgbToHsv(nr, ng, nb));
        setHexDraft(next);
        onChange(next);
      }
    } catch {
      // User canceled eyedropper
    }
  };

  const themeAttr =
    typeof document !== "undefined"
      ? document.documentElement.getAttribute("data-theme") ?? "dark_studio"
      : "dark_studio";

  const popover =
    open && typeof document !== "undefined"
      ? createPortal(
          <div
            ref={popoverRef}
            data-theme={themeAttr}
            className="color-popover"
            role="dialog"
            aria-label={ariaLabel}
            style={{ left: `${coords.left}px`, top: `${coords.top}px`, width: `${POPOVER_W}px` }}
            onPointerDown={(e) => e.stopPropagation()}
            onClick={(e) => e.stopPropagation()}
          >
            {/* 2D Saturation × Value Gradient */}
            <div
              ref={svRef}
              className="cp-sv-area"
              style={{
                backgroundColor: `hsl(${Math.round(hsv[0])}, 100%, 50%)`,
              }}
              onPointerDown={(e) => {
                e.preventDefault();
                e.currentTarget.setPointerCapture(e.pointerId);
                if (!dragActiveRef.current) {
                  dragActiveRef.current = true;
                  onDragStart?.();
                }
                pickSvAt(e.clientX, e.clientY);
              }}
              onPointerMove={(e) => {
                if (!dragActiveRef.current || e.buttons !== 1) return;
                pickSvAt(e.clientX, e.clientY);
              }}
              onPointerUp={(e) => {
                if (!dragActiveRef.current) return;
                dragActiveRef.current = false;
                if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                  e.currentTarget.releasePointerCapture(e.pointerId);
                }
                onDragEnd?.();
              }}
              onPointerCancel={(e) => {
                if (!dragActiveRef.current) return;
                dragActiveRef.current = false;
                if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                  e.currentTarget.releasePointerCapture(e.pointerId);
                }
                onDragEnd?.();
              }}
            >
              <span
                className="cp-sv-reticle"
                style={{
                  left: `${hsv[1] * 100}%`,
                  top: `${(1 - hsv[2]) * 100}%`,
                }}
              />
            </div>

            {/* Horizontal Hue Spectrum Bar */}
            <div
              ref={hueRef}
              className="cp-hue-bar"
              onPointerDown={(e) => {
                e.preventDefault();
                e.currentTarget.setPointerCapture(e.pointerId);
                if (!dragActiveRef.current) {
                  dragActiveRef.current = true;
                  onDragStart?.();
                }
                pickHueAt(e.clientX);
              }}
              onPointerMove={(e) => {
                if (!dragActiveRef.current || e.buttons !== 1) return;
                pickHueAt(e.clientX);
              }}
              onPointerUp={(e) => {
                if (!dragActiveRef.current) return;
                dragActiveRef.current = false;
                if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                  e.currentTarget.releasePointerCapture(e.pointerId);
                }
                onDragEnd?.();
              }}
              onPointerCancel={(e) => {
                if (!dragActiveRef.current) return;
                dragActiveRef.current = false;
                if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                  e.currentTarget.releasePointerCapture(e.pointerId);
                }
                onDragEnd?.();
              }}
            >
              <span
                className="cp-hue-needle"
                style={{ left: `${(hsv[0] / 360) * 100}%` }}
              />
            </div>

            {/* HEX + Screen Eyedropper Row */}
            <div className="cp-hex-row">
              <span
                className="cp-preview-well"
                style={{ backgroundColor: normalized }}
                aria-hidden="true"
              />
              <input
                type="text"
                aria-label="Hex color"
                className="cp-hex-input tnum"
                value={hexDraft}
                maxLength={7}
                onChange={(e) => setHexDraft(e.target.value.toUpperCase())}
                onBlur={() => commitHexDraft(hexDraft)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    commitHexDraft(hexDraft);
                  }
                }}
              />
              {eyeDropperCtor && (
                <button
                  type="button"
                  className="cp-eye-btn"
                  title="Pick color from screen"
                  aria-label="Pick color from screen"
                  onClick={() => {
                    void handleScreenEyedropper();
                  }}
                >
                  <IconEyedropper size={13} />
                </button>
              )}
            </div>

            {/* R / G / B Numeric Inputs */}
            <div className="cp-rgb-row">
              {(
                [
                  ["R", r255, 0],
                  ["G", g255, 1],
                  ["B", b255, 2],
                ] as const
              ).map(([chLabel, chVal, chIdx]) => (
                <label key={chLabel} className="cp-rgb-field">
                  <span className="cp-rgb-tag">{chLabel}</span>
                  <input
                    type="number"
                    min={0}
                    max={255}
                    value={chVal}
                    aria-label={`${ariaLabel} ${chLabel}`}
                    className="cp-rgb-num tnum"
                    onChange={(e) => handleRgbChannel(chIdx, e.target.value)}
                  />
                </label>
              ))}
            </div>

            {/* Studio Gel & Clay Utility Swatches */}
            <div className="cp-gel-row" role="group" aria-label="Studio Color Presets">
              {STUDIO_GEL_SWATCHES.map((sw) => (
                <button
                  key={sw.hex}
                  type="button"
                  className={`cp-gel-btn ${normalized === sw.hex ? "is-active" : ""}`}
                  style={{ backgroundColor: sw.hex }}
                  title={`${sw.label} (${sw.hex})`}
                  aria-label={`Select ${sw.label}`}
                  onClick={() => {
                    const [nr, ng, nb] = hexToRgb255(sw.hex);
                    lastEmittedRef.current = sw.hex;
                    setHsv(rgbToHsv(nr, ng, nb));
                    setHexDraft(sw.hex);
                    onChange(sw.hex);
                  }}
                />
              ))}
            </div>
          </div>,
          document.body
        )
      : null;

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        aria-label={ariaLabel}
        aria-expanded={open}
        className={compact ? "color-trigger compact" : "color-trigger"}
        onPointerDown={(e) => e.stopPropagation()}
        onClick={(e) => {
          e.stopPropagation();
          setOpen((v) => !v);
        }}
        title="Open Studio Color Picker"
      >
        <span className="color-swatch-well" style={{ backgroundColor: normalized }} />
        <span className="color-hex-code tnum">{normalized}</span>
      </button>
      {popover}
    </>
  );
};

export const ColorSwatchInput = React.memo(ColorSwatchInputInner);
