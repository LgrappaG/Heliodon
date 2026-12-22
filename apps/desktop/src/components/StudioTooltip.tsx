import React, {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";

interface TooltipPlacement {
  text: string;
  x: number;
  y: number;
  placement: "top" | "bottom";
  warm: boolean;
}

interface TooltipContextValue {
  scheduleShow: (
    anchor: HTMLElement,
    text: string,
    placement?: "top" | "bottom"
  ) => void;
  hideNow: () => void;
}

const TooltipContext = createContext<TooltipContextValue>({
  scheduleShow: () => {},
  hideNow: () => {},
});

const COLD_DELAY_MS = 400;
const WARM_WINDOW_MS = 600;

export const StudioTooltipProvider: React.FC<{ children: React.ReactNode }> = ({
  children,
}) => {
  const [tip, setTip] = useState<TooltipPlacement | null>(null);
  const isOpenRef = useRef<boolean>(false);
  const openTimerRef = useRef<number | null>(null);
  const lastClosedAtRef = useRef<number>(0);

  const clearTimer = useCallback(() => {
    if (openTimerRef.current !== null) {
      window.clearTimeout(openTimerRef.current);
      openTimerRef.current = null;
    }
  }, []);

  const hideNow = useCallback(() => {
    clearTimer();
    const wasOpen = isOpenRef.current;
    isOpenRef.current = false;
    if (wasOpen) {
      lastClosedAtRef.current = performance.now();
    }
    setTip(null);
  }, [clearTimer]);

  const scheduleShow = useCallback(
    (anchor: HTMLElement, text: string, placement: "top" | "bottom" = "bottom") => {
      if (!text) {
        return;
      }
      clearTimer();
      const now = performance.now();
      const isWarm =
        isOpenRef.current ||
        (lastClosedAtRef.current > 0 && now - lastClosedAtRef.current < WARM_WINDOW_MS);

      const computeRect = (): TooltipPlacement | null => {
        if (!anchor.isConnected) {
          return null;
        }
        const rect = anchor.getBoundingClientRect();
        const resolvedPlacement =
          placement === "bottom" && rect.bottom + 34 > window.innerHeight
            ? "top"
            : placement === "top" && rect.top - 34 < 0
              ? "bottom"
              : placement;
        return {
          text,
          x: Math.min(Math.max(rect.left + rect.width * 0.5, 48), window.innerWidth - 48),
          y: resolvedPlacement === "bottom" ? rect.bottom + 6 : rect.top - 6,
          placement: resolvedPlacement,
          warm: isWarm,
        };
      };

      if (isWarm) {
        const next = computeRect();
        if (next) {
          isOpenRef.current = true;
          setTip(next);
        }
        return;
      }

      openTimerRef.current = window.setTimeout(() => {
        openTimerRef.current = null;
        const next = computeRect();
        if (next) {
          isOpenRef.current = true;
          setTip(next);
        }
      }, COLD_DELAY_MS);
    },
    [clearTimer]
  );

  const contextValue = useMemo(
    () => ({ scheduleShow, hideNow }),
    [scheduleShow, hideNow]
  );

  useEffect(() => {
    const onPointerDown = () => hideNow();
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        hideNow();
      }
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("blur", onPointerDown);
    return () => {
      clearTimer();
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("blur", onPointerDown);
    };
  }, [clearTimer, hideNow]);

  return (
    <TooltipContext.Provider value={contextValue}>
      {children}
      {tip &&
        typeof document !== "undefined" &&
        createPortal(
          <div
            className={`studio-tooltip ${tip.placement === "top" ? "is-top" : "is-bottom"}${tip.warm ? " is-warm" : ""}`}
            role="tooltip"
            style={{
              left: `${tip.x}px`,
              top: `${tip.y}px`,
            }}
          >
            {tip.text}
          </div>,
          document.body
        )}
    </TooltipContext.Provider>
  );
};

interface StudioTooltipProps {
  label: string;
  placement?: "top" | "bottom";
  children: React.ReactElement;
}

export const StudioTooltip: React.FC<StudioTooltipProps> = ({
  label,
  placement = "bottom",
  children,
}) => {
  const { scheduleShow, hideNow } = useContext(TooltipContext);
  const childProps = children.props as Record<string, unknown>;

  if (Boolean(childProps.disabled)) {
    return (
      <span
        style={{ display: "inline-flex" }}
        aria-label={(childProps["aria-label"] as string | undefined) ?? label}
        onMouseEnter={(e) => scheduleShow(e.currentTarget, label, placement)}
        onMouseLeave={() => hideNow()}
        onPointerDown={() => hideNow()}
      >
        {children}
      </span>
    );
  }

  return React.cloneElement(children, {
    "aria-label": (childProps["aria-label"] as string | undefined) ?? label,
    onMouseEnter: (e: React.MouseEvent<HTMLElement>) => {
      scheduleShow(e.currentTarget, label, placement);
      if (typeof childProps.onMouseEnter === "function") {
        (childProps.onMouseEnter as (ev: React.MouseEvent<HTMLElement>) => void)(e);
      }
    },
    onMouseLeave: (e: React.MouseEvent<HTMLElement>) => {
      hideNow();
      if (typeof childProps.onMouseLeave === "function") {
        (childProps.onMouseLeave as (ev: React.MouseEvent<HTMLElement>) => void)(e);
      }
    },
    onPointerDown: (e: React.PointerEvent<HTMLElement>) => {
      hideNow();
      if (typeof childProps.onPointerDown === "function") {
        (childProps.onPointerDown as (ev: React.PointerEvent<HTMLElement>) => void)(e);
      }
    },
  } as Record<string, unknown>);
};
