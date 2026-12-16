export function srgbChannelToLinear(c: number): number {
  return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
}

export function linearChannelToSrgb(c: number): number {
  const clamped = Math.max(0, Math.min(1, c));
  return clamped <= 0.0031308
    ? clamped * 12.92
    : 1.055 * Math.pow(clamped, 1 / 2.4) - 0.055;
}

export function hexToLinearRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "").trim();
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) {
    return [1, 1, 1];
  }
  const r = Number.parseInt(clean.slice(0, 2), 16) / 255;
  const g = Number.parseInt(clean.slice(2, 4), 16) / 255;
  const b = Number.parseInt(clean.slice(4, 6), 16) / 255;
  return [srgbChannelToLinear(r), srgbChannelToLinear(g), srgbChannelToLinear(b)];
}

export function linearRgbToHex(rgb: [number, number, number]): string {
  const r = Math.round(linearChannelToSrgb(rgb[0]) * 255);
  const g = Math.round(linearChannelToSrgb(rgb[1]) * 255);
  const b = Math.round(linearChannelToSrgb(rgb[2]) * 255);
  const toHex = (n: number) => Math.max(0, Math.min(255, n)).toString(16).padStart(2, "0").toUpperCase();
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

export function kelvinToSrgbHex(kelvin: number): string {
  const k = Math.max(1800, Math.min(12000, kelvin)) / 100;
  let r: number;
  let g: number;
  let b: number;
  if (k <= 66) {
    r = 255;
    g = Math.max(0, Math.min(255, 99.4708 * Math.log(k) - 161.1195));
    b = k <= 19 ? 0 : Math.max(0, Math.min(255, 138.5177 * Math.log(k - 10) - 305.0448));
  } else {
    r = Math.max(0, Math.min(255, 329.6987 * Math.pow(k - 60, -0.1332)));
    g = Math.max(0, Math.min(255, 288.1221 * Math.pow(k - 60, -0.0755)));
    b = 255;
  }
  const toHex = (n: number) => Math.round(n).toString(16).padStart(2, "0").toUpperCase();
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

export function hexToRgb255(hex: string): [number, number, number] {
  const clean = hex.replace("#", "").trim();
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) {
    return [255, 255, 255];
  }
  return [
    Number.parseInt(clean.slice(0, 2), 16),
    Number.parseInt(clean.slice(2, 4), 16),
    Number.parseInt(clean.slice(4, 6), 16),
  ];
}

export function rgb255ToHex(r: number, g: number, b: number): string {
  const toHex = (n: number) =>
    Math.max(0, Math.min(255, Math.round(n)))
      .toString(16)
      .padStart(2, "0")
      .toUpperCase();
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

/** Converts sRGB 0..255 to [h (0..360), s (0..1), v (0..1)]. */
export function rgbToHsv(r255: number, g255: number, b255: number): [number, number, number] {
  const r = Math.max(0, Math.min(255, r255)) / 255;
  const g = Math.max(0, Math.min(255, g255)) / 255;
  const b = Math.max(0, Math.min(255, b255)) / 255;
  const maxC = Math.max(r, g, b);
  const minC = Math.min(r, g, b);
  const d = maxC - minC;
  let h = 0;
  if (d > 1e-6) {
    if (maxC === r) h = ((g - b) / d) % 6;
    else if (maxC === g) h = (b - r) / d + 2;
    else h = (r - g) / d + 4;
    h = ((h * 60) % 360 + 360) % 360;
  }
  const s = maxC <= 1e-6 ? 0 : d / maxC;
  return [h, s, maxC];
}

/** Converts [h (0..360), s (0..1), v (0..1)] to sRGB 0..255. */
export function hsvToRgb255(h: number, s: number, v: number): [number, number, number] {
  const hh = ((h % 360) + 360) % 360;
  const ss = Math.max(0, Math.min(1, s));
  const vv = Math.max(0, Math.min(1, v));
  const c = vv * ss;
  const x = c * (1 - Math.abs(((hh / 60) % 2) - 1));
  const m = vv - c;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hh < 60) [r1, g1, b1] = [c, x, 0];
  else if (hh < 120) [r1, g1, b1] = [x, c, 0];
  else if (hh < 180) [r1, g1, b1] = [0, c, x];
  else if (hh < 240) [r1, g1, b1] = [0, x, c];
  else if (hh < 300) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];
  return [
    Math.round((r1 + m) * 255),
    Math.round((g1 + m) * 255),
    Math.round((b1 + m) * 255),
  ];
}
