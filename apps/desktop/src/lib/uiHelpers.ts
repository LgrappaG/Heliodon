import type { HeliodonState } from "../types/heliodon";
import { rgb255ToHex } from "./colorUtils";

/**
 * Middle-truncates a long asset/file/preset name while preserving its suffix/extension.
 */
export function middleTruncate(value: string, maxChars = 24): string {
  const trimmed = value.trim();
  if (trimmed.length <= maxChars || maxChars < 7) {
    return trimmed;
  }
  const tailBudget = Math.max(4, Math.min(10, Math.floor((maxChars - 1) * 0.4)));
  const headBudget = Math.max(2, maxChars - 1 - tailBudget);
  return `${trimmed.slice(0, headBudget)}\u2026${trimmed.slice(trimmed.length - tailBudget)}`;
}

/**
 * Computes complementary bounce/fill Kelvin matching Rust `crates/formcore/src/state.rs`.
 */
export function complementaryBounceKelvin(keyKelvin: number): number {
  const k = Math.min(12000, Math.max(1800, keyKelvin));
  const raw = k <= 5500 ? 5500 + (5500 - k) * 0.78 : 5500 - (k - 5500) * 0.85;
  return Math.round(Math.min(10500, Math.max(2200, raw)));
}

function srgbChannelFromLinear(c: number): number {
  const clamped = Math.min(1, Math.max(0, c));
  return clamped <= 0.0031308
    ? 12.92 * clamped
    : 1.055 * Math.pow(clamped, 1 / 2.4) - 0.055;
}

function linearChannelFromSrgb(c: number): number {
  return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
}

/**
 * Converts Kelvin temperature (1800K..12000K) to #RRGGBB matching Rust `kelvin_to_srgb`.
 */
export function kelvinToHex(kelvin: number): string {
  const temp = Math.min(12000, Math.max(1800, kelvin)) / 100;
  let r: number;
  let g: number;
  let b: number;

  if (temp <= 66) {
    r = 255;
    g = 99.4708025861 * Math.log(temp) - 161.1195681661;
    b =
      temp >= 66
        ? 255
        : temp <= 19
          ? 0
          : 138.5177312231 * Math.log(temp - 10) - 305.0447927307;
  } else {
    r = 329.698727446 * Math.pow(temp - 60, -0.1332047592);
    g = 288.1221695283 * Math.pow(temp - 60, -0.0755148492);
    b = 255;
  }

  return rgb255ToHex(
    Math.min(255, Math.max(0, Math.round(r))),
    Math.min(255, Math.max(0, Math.round(g))),
    Math.min(255, Math.max(0, Math.round(b)))
  );
}

function kelvinToGroundHex(kelvin: number): string {
  const skyHex = kelvinToHex(kelvin);
  const rSrgb = Number.parseInt(skyHex.slice(1, 3), 16) / 255;
  const gSrgb = Number.parseInt(skyHex.slice(3, 5), 16) / 255;
  const bSrgb = Number.parseInt(skyHex.slice(5, 7), 16) / 255;
  const rGround = Math.round(srgbChannelFromLinear(linearChannelFromSrgb(rSrgb) * 0.25) * 255);
  const gGround = Math.round(srgbChannelFromLinear(linearChannelFromSrgb(gSrgb) * 0.25) * 255);
  const bGround = Math.round(srgbChannelFromLinear(linearChannelFromSrgb(bSrgb) * 0.25) * 255);
  return rgb255ToHex(rGround, gGround, bGround);
}

/**
 * Mirrors Rust `sync_warm_key_cool_bounce` when `warm_key_cool_bounce_lock` is enabled.
 */
export function applyWarmKeyCoolBounce(state: HeliodonState): HeliodonState {
  if (!state.lighting.warm_key_cool_bounce_lock) {
    return state;
  }
  const key = state.lighting.lights[0];
  if (!key) {
    return state;
  }
  const bounceK = complementaryBounceKelvin(key.kelvin);
  const skyHex = kelvinToHex(bounceK);
  const groundHex = kelvinToGroundHex(bounceK);

  let lightsChanged = false;
  const nextLights = state.lighting.lights.map((light, idx) => {
    if (idx === 0 || light.kind !== "fill") {
      return light;
    }
    if (
      light.kelvin === bounceK &&
      light.color_mode === "kelvin" &&
      light.tint_rgb[0] === 1 &&
      light.tint_rgb[1] === 1 &&
      light.tint_rgb[2] === 1
    ) {
      return light;
    }
    lightsChanged = true;
    return {
      ...light,
      kelvin: bounceK,
      color_mode: "kelvin" as const,
      tint_rgb: [1, 1, 1] as [number, number, number],
    };
  });

  const hemi = state.lighting.hemisphere;
  if (
    !lightsChanged &&
    hemi.enabled &&
    hemi.sky_hex === skyHex &&
    hemi.ground_hex === groundHex
  ) {
    return state;
  }

  return {
    ...state,
    lighting: {
      ...state.lighting,
      hemisphere: {
        ...hemi,
        enabled: true,
        sky_hex: skyHex,
        ground_hex: groundHex,
      },
      lights: lightsChanged ? nextLights : state.lighting.lights,
    },
  };
}

/**
 * Freezes CSS transitions across the document for two animation frames when swapping themes.
 */
export function triggerThemeSwitchFreeze(): void {
  if (typeof document === "undefined") {
    return;
  }
  const root = document.documentElement;
  root.classList.add("theme-switching");
  const clear = () => {
    root.classList.remove("theme-switching");
  };
  if (typeof requestAnimationFrame === "function") {
    requestAnimationFrame(() => {
      requestAnimationFrame(clear);
    });
  } else {
    setTimeout(clear, 34);
  }
}
