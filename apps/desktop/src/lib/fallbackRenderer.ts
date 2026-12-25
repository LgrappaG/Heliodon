import {
  computeViewport3dRect,
  isHandAsset,
  resolveSceneSlots,
  supportsLoomisGuides,
  type HdriSource,
  type HeliodonState,
  type LightEntry,
  type PickedPixel,
  type SceneSlotState,
  type ViewportRect,
} from "../types/heliodon";
import { linearChannelToSrgb } from "./colorUtils";

export interface FallbackRefPhotoSource {
  canvas: HTMLCanvasElement;
  width: number;
  height: number;
}

export interface FallbackRenderOptions {
  suppressOverlays?: boolean;
}

export interface ProjectedGizmo {
  id: string;
  xPx: number;
  yPx: number;
  depth: number;
  occluded: boolean;
  azimuthDeg: number;
  elevationDeg: number;
}

export interface FallbackGizmoVisual {
  cursorInside: boolean;
  hoveredLightIdx: number;
  selectedLightIdx: number;
  draggingLightIdx: number;
  scrollGaugeActive?: boolean;
}

interface Vec3 {
  x: number;
  y: number;
  z: number;
}

function degToRad(deg: number): number {
  return (deg * Math.PI) / 180;
}

export function sphericalToDir(azDeg: number, elDeg: number): Vec3 {
  const az = degToRad(azDeg);
  const el = degToRad(elDeg);
  return {
    x: Math.cos(el) * Math.sin(az),
    y: Math.sin(el),
    z: Math.cos(el) * Math.cos(az),
  };
}

export function dirToSpherical(v: Vec3, fallbackAz = 0): { azimuthDeg: number; elevationDeg: number } {
  const n = normalize(v);
  const el = (Math.asin(Math.max(-1, Math.min(1, n.y))) * 180) / Math.PI;
  const horiz = n.x * n.x + n.z * n.z;
  const az = horiz > 1e-6 ? (Math.atan2(n.x, n.z) * 180) / Math.PI : fallbackAz;
  return {
    azimuthDeg: Math.max(-180, Math.min(180, az)),
    elevationDeg: Math.max(-90, Math.min(90, el)),
  };
}

function cross(a: Vec3, b: Vec3): Vec3 {
  return {
    x: a.y * b.z - a.z * b.y,
    y: a.z * b.x - a.x * b.z,
    z: a.x * b.y - a.y * b.x,
  };
}

function normalize(v: Vec3): Vec3 {
  const len = Math.hypot(v.x, v.y, v.z) || 1;
  return { x: v.x / len, y: v.y / len, z: v.z / len };
}

function dot(a: Vec3, b: Vec3): number {
  return a.x * b.x + a.y * b.y + a.z * b.z;
}

function rotateAroundAxis(v: Vec3, axis: Vec3, angleRad: number): Vec3 {
  const k = normalize(axis);
  const cosA = Math.cos(angleRad);
  const sinA = Math.sin(angleRad);
  const kdv = dot(k, v);
  const kxv = cross(k, v);
  return normalize({
    x: v.x * cosA + kxv.x * sinA + k.x * kdv * (1 - cosA),
    y: v.y * cosA + kxv.y * sinA + k.y * kdv * (1 - cosA),
    z: v.z * cosA + kxv.z * sinA + k.z * kdv * (1 - cosA),
  });
}

export function getCameraBasis(yawDeg: number, pitchDeg: number): {
  right: Vec3;
  up: Vec3;
  camDir: Vec3;
} {
  const camDir = normalize(sphericalToDir(yawDeg, pitchDeg));
  const worldUp: Vec3 = Math.abs(camDir.y) > 0.96 ? { x: 0, y: 0, z: -1 } : { x: 0, y: 1, z: 0 };
  const right = normalize(cross(worldUp, camDir));
  const up = normalize(cross(camDir, right));
  return { right, up, camDir };
}

export function arcballRotateLightDir(
  dir: Vec3,
  camYawDeg: number,
  camPitchDeg: number,
  dxNorm: number,
  dyNorm: number,
  flipH: boolean
): Vec3 {
  const { right, up } = getCameraBasis(camYawDeg, camPitchDeg);
  const sx = flipH ? -dxNorm : dxNorm;
  const r1 = rotateAroundAxis(dir, up, sx * Math.PI);
  return rotateAroundAxis(r1, right, dyNorm * Math.PI);
}

/** Camera-adaptive gizmo orbit radius so orbs remain inside viewport even at 85mm-135mm focal lengths. */
export function effectiveOrbitRadius(distance: number, focalLengthMm: number): number {
  const focalMm = Math.max(16, Math.min(200, focalLengthMm));
  const fovRad = 2 * Math.atan(12 / focalMm);
  const frustumHalfH = distance * Math.tan(0.5 * fovRad);
  return Math.max(0.64, Math.min(1.05, frustumHalfH * 0.85));
}

/** 1:1 virtual-sphere cursor mapping with smooth front/back wrap across the rim. */
export function directSphereLightDir(
  camYawDeg: number,
  camPitchDeg: number,
  xPx: number,
  yPx: number,
  centerX: number,
  centerY: number,
  orbitRadiusPx: number,
  flipH: boolean,
  startedBack: boolean
): Vec3 {
  const { right, up, camDir } = getCameraBasis(camYawDeg, camPitchDeg);
  const rSafe = Math.max(24, orbitRadiusPx);
  const rawNx = (xPx - centerX) / rSafe;
  const nx = flipH ? -rawNx : rawNx;
  const ny = -(yPx - centerY) / rSafe;
  const rr = Math.hypot(nx, ny);
  const [u, v] = rr > 1e-5 ? [nx / rr, ny / rr] : [1, 0];

  const halfPi = Math.PI * 0.5;
  let theta: number;
  if (!startedBack) {
    theta =
      rr <= 1
        ? Math.asin(rr)
        : Math.min(Math.PI - 0.04, halfPi + (rr - 1) * halfPi);
  } else {
    theta =
      rr <= 1
        ? Math.PI - Math.asin(rr)
        : Math.max(0.04, halfPi - (rr - 1) * halfPi);
  }

  const sinT = Math.sin(theta);
  const cosT = Math.cos(theta);
  return normalize({
    x: (right.x * u + up.x * v) * sinT + camDir.x * cosT,
    y: (right.y * u + up.y * v) * sinT + camDir.y * cosT,
    z: (right.z * u + up.z * v) * sinT + camDir.z * cosT,
  });
}

export function projectLightToGizmo(
  light: LightEntry,
  cameraYawDeg: number,
  cameraPitchDeg: number,
  centerX: number,
  centerY: number,
  orbitRadiusPx: number,
  flipH = false
): ProjectedGizmo {
  const dir = sphericalToDir(light.azimuth_deg, light.elevation_deg);
  const { right, up, camDir } = getCameraBasis(cameraYawDeg, cameraPitchDeg);
  const sx = dot(dir, right) * (flipH ? -1 : 1);
  const sy = dot(dir, up);
  const depth = dot(dir, camDir);
  const perpDist = Math.hypot(sx, sy);
  const occluded = depth < -0.02 && perpDist < 0.56;
  return {
    id: light.id,
    xPx: centerX + sx * orbitRadiusPx,
    yPx: centerY - sy * orbitRadiusPx,
    depth,
    occluded,
    azimuthDeg: light.azimuth_deg,
    elevationDeg: light.elevation_deg,
  };
}

export function kelvinToRgb01(kelvin: number): [number, number, number] {
  const k = Math.max(1800, Math.min(12000, kelvin)) / 100;
  let r: number;
  let g: number;
  let b: number;
  if (k <= 66) {
    r = 1;
    g = Math.max(0, Math.min(1, (99.4708 * Math.log(k) - 161.1195) / 255));
    b =
      k <= 19
        ? 0
        : Math.max(0, Math.min(1, (138.5177 * Math.log(k - 10) - 305.0448) / 255));
  } else {
    r = Math.max(0, Math.min(1, (329.6987 * Math.pow(k - 60, -0.1332)) / 255));
    g = Math.max(0, Math.min(1, (288.1221 * Math.pow(k - 60, -0.0755)) / 255));
    b = 1;
  }
  return [r, g, b];
}

function hexToRgb01(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  if (clean.length !== 6) {
    return [0.76, 0.72, 0.68];
  }
  const n = Number.parseInt(clean, 16);
  if (Number.isNaN(n)) {
    return [0.76, 0.72, 0.68];
  }
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

function hdriAmbientColor(source: HdriSource): [number, number, number] {
  switch (source) {
    case "softbox_dome":
      return [0.18, 0.2, 0.23];
    case "north_light":
      return [0.15, 0.19, 0.26];
    case "warm_rim":
      return [0.24, 0.17, 0.12];
    case "golden_sky":
      return [0.26, 0.2, 0.13];
    case "custom":
      return [0.22, 0.21, 0.2];
  }
}

function activeLights(lights: LightEntry[]): LightEntry[] {
  const soloLights = lights.filter((l) => l.enabled && l.solo);
  if (soloLights.length > 0) {
    return soloLights;
  }
  return lights.filter((l) => l.enabled && !l.muted);
}

function okLabLuminance(r: number, g: number, b: number): number {
  const l = 0.41222147 * r + 0.53633253 * g + 0.05144599 * b;
  const m = 0.21190349 * r + 0.68069954 * g + 0.10739695 * b;
  const s = 0.08830246 * r + 0.28171883 * g + 0.6299787 * b;
  return (
    0.21045425 * Math.cbrt(Math.max(0, l)) +
    0.79361778 * Math.cbrt(Math.max(0, m)) -
    0.00407204 * Math.cbrt(Math.max(0, s))
  );
}

function rec709Luminance(r: number, g: number, b: number): number {
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function pickPixelFromRgbaBuffer(
  rgba: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number,
  xPx: number,
  yPx: number
): PickedPixel | null {
  if (width <= 0 || height <= 0) {
    return null;
  }
  const ix = Math.max(0, Math.min(width - 1, Math.floor(xPx)));
  const iy = Math.max(0, Math.min(height - 1, Math.floor(yPx)));
  const idx = (iy * width + ix) * 4;
  if (idx + 3 >= rgba.length) {
    return null;
  }
  const r = rgba[idx];
  const g = rgba[idx + 1];
  const b = rgba[idx + 2];
  const a = rgba[idx + 3];
  const rf = r / 255;
  const gf = g / 255;
  const bf = b / 255;
  const maxC = Math.max(rf, gf, bf);
  const minC = Math.min(rf, gf, bf);
  const l = 0.5 * (maxC + minC);
  const delta = maxC - minC;
  let hDeg = 0;
  let sPct = 0;
  if (delta > 1e-5) {
    sPct = Math.min(1, delta / Math.max(1e-5, 1 - Math.abs(2 * l - 1))) * 100;
    const hRaw =
      maxC === rf
        ? ((gf - bf) / delta) % 6
        : maxC === gf
          ? (bf - rf) / delta + 2
          : (rf - gf) / delta + 4;
    hDeg = ((hRaw * 60) % 360 + 360) % 360;
  }
  const toLinear = (c: number) =>
    c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  const oklabLPct = Math.max(
    0,
    Math.min(100, okLabLuminance(toLinear(rf), toLinear(gf), toLinear(bf)) * 100)
  );
  const hex = `#${[r, g, b].map((v) => v.toString(16).padStart(2, "0").toUpperCase()).join("")}`;
  return {
    r,
    g,
    b,
    a,
    oklabLPct,
    hDeg,
    sPct,
    lPct: l * 100,
    hex,
    valid: true,
  };
}

export function pickPixelFromCanvas(
  canvas: HTMLCanvasElement,
  xPx: number,
  yPx: number
): PickedPixel | null {
  const ctx = canvas.getContext("2d");
  if (!ctx || canvas.width <= 0 || canvas.height <= 0) {
    return null;
  }
  const ix = Math.max(0, Math.min(canvas.width - 1, Math.floor(xPx)));
  const iy = Math.max(0, Math.min(canvas.height - 1, Math.floor(yPx)));
  const d = ctx.getImageData(ix, iy, 1, 1).data;
  return pickPixelFromRgbaBuffer(d, 1, 1, 0, 0);
}

function drawDiegeticGlyphs(
  ctx: CanvasRenderingContext2D,
  state: HeliodonState,
  vp3d: ViewportRect,
  gizmos?: FallbackGizmoVisual
): void {
  if (!state.ui.gizmos_visible || state.material.preset === "matcap") {
    return;
  }
  const cx = vp3d.x + vp3d.w * 0.5;
  const cy = vp3d.y + vp3d.h * 0.5;
  const orbitR =
    Math.min(vp3d.w, vp3d.h) *
    0.32 *
    effectiveOrbitRadius(state.camera.distance, state.camera.focal_length_mm);
  const vis = gizmos ?? {
    cursorInside: true,
    hoveredLightIdx: -1,
    selectedLightIdx: 0,
    draggingLightIdx: -1,
  };

  for (let i = 0; i < state.lighting.lights.length; i++) {
    const l = state.lighting.lights[i];
    const p = projectLightToGizmo(
      l,
      state.camera.yaw_deg,
      state.camera.pitch_deg,
      cx,
      cy,
      orbitR,
      state.camera.flip_h
    );

    const isDrag = vis.draggingLightIdx === i;
    const isHov = vis.hoveredLightIdx === i;
    const isSel = vis.selectedLightIdx === i;
    let opacity = isSel ? 0.94 : 0.72;
    if (isDrag) opacity = 1.0;
    else if (isHov) opacity = 1.0;
    else if (vis.draggingLightIdx >= 0 || vis.hoveredLightIdx >= 0) opacity = 0.24;
    else if (!vis.cursorInside) opacity = state.ui.gizmos_auto_hide ? 0.0 : 0.82;
    else if (l.muted || !l.enabled) opacity = 0.18;

    if (opacity <= 0.01) continue;
    if (p.occluded) opacity *= 0.36;

    let r8: number;
    let g8: number;
    let b8: number;
    if (l.color_mode === "rgb") {
      r8 = Math.round(linearChannelToSrgb(l.tint_rgb[0]) * 255);
      g8 = Math.round(linearChannelToSrgb(l.tint_rgb[1]) * 255);
      b8 = Math.round(linearChannelToSrgb(l.tint_rgb[2]) * 255);
    } else {
      const kRgb = kelvinToRgb01(l.kelvin);
      r8 = Math.round(kRgb[0] * linearChannelToSrgb(l.tint_rgb[0]) * 255);
      g8 = Math.round(kRgb[1] * linearChannelToSrgb(l.tint_rgb[1]) * 255);
      b8 = Math.round(kRgb[2] * linearChannelToSrgb(l.tint_rgb[2]) * 255);
    }
    const radius = isHov || isDrag ? 8.5 : isSel ? 7.2 : 6.2;

    // Pure solid light orb ONLY (zero outer orbit rings, spoke lines, aim ticks, or gauge arcs).
    ctx.save();
    ctx.translate(p.xPx, p.yPx);
    ctx.fillStyle = `rgba(${r8}, ${g8}, ${b8}, ${opacity.toFixed(3)})`;
    ctx.beginPath();
    ctx.arc(0, 0, p.occluded ? radius * 0.85 : radius, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }
}

function applyValueFilterToImageData(
  img: ImageData,
  state: HeliodonState
): void {
  const vm = state.value_study.value_mode;
  if (vm === "off") return;
  const bias = state.value_study.notan_threshold_bias;
  const d = img.data;
  for (let i = 0; i < d.length; i += 4) {
    const a = d[i + 3];
    if (a < 8) continue;
    const toLin = (u8: number) => {
      const c = u8 / 255;
      return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
    };
    const lr = toLin(d[i]);
    const lg = toLin(d[i + 1]);
    const lb = toLin(d[i + 2]);
    let g = 128;
    if (vm === "oklab") {
      g = Math.round(Math.max(0, Math.min(1, linearChannelToSrgb(okLabLuminance(lr, lg, lb)))) * 255);
    } else if (vm === "rec709") {
      g = Math.round(Math.max(0, Math.min(1, linearChannelToSrgb(rec709Luminance(lr, lg, lb)))) * 255);
    } else if (vm === "notan_2t") {
      const lum = Math.max(0, Math.min(1, okLabLuminance(lr, lg, lb) + bias));
      g = Math.round((lum < 0.5 ? 0.14 : 0.88) * 255);
    } else if (vm === "notan_3t") {
      const lum = Math.max(0, Math.min(1, okLabLuminance(lr, lg, lb) + bias));
      const v = lum < 0.36 ? 0.14 : lum < 0.68 ? 0.5 : 0.88;
      g = Math.round(v * 255);
    } else if (vm === "notan_5t") {
      const lum = Math.max(0, Math.min(1, okLabLuminance(lr, lg, lb) + bias));
      const v =
        lum < 0.22 ? 0.1 : lum < 0.4 ? 0.3 : lum < 0.58 ? 0.5 : lum < 0.76 ? 0.72 : 0.9;
      g = Math.round(v * 255);
    } else if (vm === "silhouette") {
      g = 232;
    }
    d[i] = g;
    d[i + 1] = g;
    d[i + 2] = g;
  }
}

function drawRefPhotoRegion(
  ctx: CanvasRenderingContext2D,
  refPhoto: FallbackRefPhotoSource,
  dst: ViewportRect,
  state: HeliodonState,
  alpha: number
): void {
  if (dst.w <= 1 || dst.h <= 1 || refPhoto.width <= 0 || refPhoto.height <= 0 || alpha <= 0.005) {
    return;
  }
  const off = document.createElement("canvas");
  off.width = dst.w;
  off.height = dst.h;
  const octx = off.getContext("2d");
  if (!octx) return;

  const panelAspect = dst.w / dst.h;
  const refAspect = refPhoto.width / refPhoto.height;
  const scaleX = refAspect < panelAspect ? refAspect / panelAspect : 1.0;
  const scaleY = refAspect < panelAspect ? 1.0 : panelAspect / refAspect;
  const z = Math.max(0.25, Math.min(4.0, state.reference.zoom || 1.0));
  const panX = state.reference.pan_xy[0] || 0;
  const panY = state.reference.pan_xy[1] || 0;

  const drawW = dst.w * scaleX * z;
  const drawH = dst.h * scaleY * z;
  const centerX = dst.w * (0.5 + panX);
  const centerY = dst.h * (0.5 + panY);

  octx.save();
  if (state.camera.flip_h) {
    octx.translate(dst.w, 0);
    octx.scale(-1, 1);
  }
  octx.drawImage(
    refPhoto.canvas,
    centerX - drawW * 0.5,
    centerY - drawH * 0.5,
    drawW,
    drawH
  );
  octx.restore();

  if (state.reference.filter_enabled) {
    if (state.value_study.value_mode !== "off") {
      const img = octx.getImageData(0, 0, dst.w, dst.h);
      applyValueFilterToImageData(img, state);
      octx.putImageData(img, 0, 0);
    }
    if (state.value_study.squint_enabled) {
      const blurOff = document.createElement("canvas");
      blurOff.width = dst.w;
      blurOff.height = dst.h;
      const bctx = blurOff.getContext("2d");
      if (bctx) {
        bctx.drawImage(off, 0, 0);
        octx.clearRect(0, 0, dst.w, dst.h);
        octx.save();
        octx.filter = `blur(${(state.value_study.squint_amount * 7).toFixed(1)}px)`;
        octx.drawImage(blurOff, 0, 0);
        octx.restore();
      }
    }
  }

  ctx.save();
  ctx.beginPath();
  ctx.rect(dst.x, dst.y, dst.w, dst.h);
  ctx.clip();
  ctx.globalAlpha = Math.max(0, Math.min(1, alpha));
  ctx.drawImage(off, dst.x, dst.y);
  ctx.restore();
}

interface FallbackLandmarkSpec {
  cx: number;
  cy: number;
  cz: number;
  r: number;
  browRatio: number;
  noseRatio: number;
  chinRatio: number;
  axX: number;
  axZ: number;
  facingYawDeg: number;
}

function getFallbackLandmarks(assetId: string): FallbackLandmarkSpec | null {
  if (!supportsLoomisGuides(assetId)) return null;
  if (assetId === "proc_sphere") {
    return { cx: 0, cy: 0, cz: 0, r: 0.5, browRatio: 0, noseRatio: -0.667, chinRatio: -1.333, axX: 0, axZ: 0, facingYawDeg: 0 };
  }
  if (assetId === "model1" || assetId === "asaro_head") {
    return { cx: 0, cy: 0.2, cz: -0.022, r: 0.292, browRatio: 0, noseRatio: -0.623, chinRatio: -1.315, axX: 0, axZ: 0, facingYawDeg: 0 };
  }
  if (assetId === "model2" || assetId === "proc_bust_proxy") {
    return { cx: 0, cy: 0.18, cz: 0.024, r: 0.157, browRatio: 0, noseRatio: -0.688, chinRatio: -1.35, axX: 0, axZ: 0, facingYawDeg: 0 };
  }
  if (assetId === "model3" || assetId === "proc_planar_head") {
    return { cx: 0, cy: 0.179, cz: 0.022, r: 0.157, browRatio: 0, noseRatio: -0.682, chinRatio: -1.338, axX: 0, axZ: 0, facingYawDeg: 0 };
  }
  if (assetId === "model4") {
    return { cx: 0.024, cy: 0.155, cz: 0.011, r: 0.246, browRatio: 0.1, noseRatio: -0.39, chinRatio: -1.12, axX: 0, axZ: 0, facingYawDeg: -90 };
  }
  if (assetId === "model5") {
    return { cx: 0, cy: 0.185, cz: -0.036, r: 0.302, browRatio: 0, noseRatio: -0.613, chinRatio: -1.288, axX: 0, axZ: 0, facingYawDeg: 0 };
  }
  return { cx: 0, cy: 0.16, cz: 0, r: 0.28, browRatio: 0, noseRatio: -0.66, chinRatio: -1.32, axX: 0, axZ: 0, facingYawDeg: 0 };
}

function projectFallbackPoint(
  p: Vec3,
  state: HeliodonState,
  vp3d: ViewportRect,
  fovRad: number
): { sx: number; sy: number; camDepth: number } | null {
  const { right, up, camDir } = getCameraBasis(state.camera.yaw_deg, state.camera.pitch_deg);
  const tgt = {
    x: state.camera.target[0] || 0,
    y: state.camera.target[1] || 0,
    z: state.camera.target[2] || 0,
  };
  const eye = {
    x: tgt.x + camDir.x * state.camera.distance,
    y: tgt.y + camDir.y * state.camera.distance,
    z: tgt.z + camDir.z * state.camera.distance,
  };
  const rel = { x: p.x - eye.x, y: p.y - eye.y, z: p.z - eye.z };
  const xCam = dot(rel, right);
  const yCam = dot(rel, up);
  const zForward = -dot(rel, camDir);
  const aspect = Math.max(0.25, vp3d.w / Math.max(1, vp3d.h));

  let ndcX: number;
  let ndcY: number;
  if (state.camera.projection === "ortho") {
    const halfH = Math.max(0.35, state.camera.distance * Math.tan(0.5 * fovRad));
    ndcX = xCam / (halfH * aspect);
    ndcY = yCam / halfH;
  } else {
    if (zForward <= 0.08) return null;
    const f = 1 / Math.tan(0.5 * fovRad);
    ndcX = (xCam * (f / aspect)) / zForward;
    ndcY = (yCam * f) / zForward;
  }
  const signedNdcX = state.camera.flip_h ? -ndcX : ndcX;
  return {
    sx: vp3d.x + (signedNdcX * 0.5 + 0.5) * vp3d.w,
    sy: vp3d.y + (0.5 - ndcY * 0.5) * vp3d.h,
    camDepth: dot({ x: p.x - tgt.x, y: p.y - tgt.y, z: p.z - tgt.z }, camDir),
  };
}

function drawFallbackGuides(
  ctx: CanvasRenderingContext2D,
  state: HeliodonState,
  vp3d: ViewportRect
): void {
  const { perspective_grid_mode, grid_opacity, loomis_guides_enabled, loomis_offset_y, loomis_scale } =
    state.guides;
  if (!loomis_guides_enabled && perspective_grid_mode === "off") return;

  const focalMm = Math.max(16, Math.min(200, state.camera.focal_length_mm));
  const fovRad = 2 * Math.atan(12 / focalMm);
  const { right, camDir } = getCameraBasis(state.camera.yaw_deg, state.camera.pitch_deg);

  ctx.save();
  ctx.beginPath();
  ctx.rect(vp3d.x, vp3d.y, vp3d.w, vp3d.h);
  ctx.clip();
  ctx.setLineDash([]);

  // 1. Continuous Horizon & 1P/2P Perspective Grid (ZERO dashed lines)
  if (perspective_grid_mode !== "off" && grid_opacity > 0.001) {
    const op = Math.max(0, Math.min(1, grid_opacity));
    const horizY =
      state.camera.projection === "ortho"
        ? vp3d.y + vp3d.h * 0.5
        : vp3d.y +
          (0.5 -
            0.5 *
              (Math.tan(degToRad(Math.max(-89, Math.min(89, state.camera.pitch_deg)))) /
                Math.max(1e-4, Math.tan(0.5 * fovRad)))) *
            vp3d.h;

    if (horizY >= vp3d.y - 2 && horizY <= vp3d.y + vp3d.h + 2) {
      ctx.strokeStyle = `rgba(218, 224, 232, ${Math.min(0.95, op * 1.15).toFixed(3)})`;
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.moveTo(vp3d.x, horizY);
      ctx.lineTo(vp3d.x + vp3d.w, horizY);
      ctx.stroke();
    }

    if (perspective_grid_mode === "grid_1p" || perspective_grid_mode === "grid_2p") {
      const groundY = -0.502;
      const angle = perspective_grid_mode === "grid_2p" ? Math.PI / 4 : 0;
      const dirU = { x: Math.cos(angle), y: 0, z: Math.sin(angle) };
      const dirV = { x: -Math.sin(angle), y: 0, z: Math.cos(angle) };
      const linesHalf = 8;
      const spacing = 0.35;
      const extent = linesHalf * spacing;
      for (let i = -linesHalf; i <= linesHalf; i++) {
        const off = i * spacing;
        const isMajor = i === 0;
        ctx.strokeStyle = `rgba(198, 206, 218, ${(op * (isMajor ? 0.95 : 0.65)).toFixed(3)})`;
        ctx.lineWidth = isMajor ? 1.2 : 1.0;

        for (const [aDir, bDir] of [
          [dirU, dirV],
          [dirV, dirU],
        ] as const) {
          ctx.beginPath();
          let started = false;
          for (let s = 0; s <= 12; s++) {
            const t = (s / 12) * 2 - 1;
            const pt = {
              x: aDir.x * off + bDir.x * t * extent,
              y: groundY,
              z: aDir.z * off + bDir.z * t * extent,
            };
            const proj = projectFallbackPoint(pt, state, vp3d, fovRad);
            if (!proj) {
              started = false;
              continue;
            }
            if (!started) {
              ctx.moveTo(proj.sx, proj.sy);
              started = true;
            } else {
              ctx.lineTo(proj.sx, proj.sy);
            }
          }
          ctx.stroke();
        }
      }
    }
  }

  // 2. Continuous 3D Loomis Guides (matching asset manifest landmarks)
  const lm = loomis_guides_enabled ? getFallbackLandmarks(state.asset.asset_id) : null;
  if (lm) {
    const offY = Math.max(-0.5, Math.min(0.5, loomis_offset_y || 0));
    const scale = Math.max(0.5, Math.min(1.6, loomis_scale || 1));
    const r = Math.max(0.05, lm.r * scale);
    const rRing = r * 1.03;
    const facingRad = degToRad(lm.facingYawDeg);
    const ttYaw = degToRad(state.asset.turntable_deg.yaw);
    const ttPitch = degToRad(state.asset.turntable_deg.pitch);
    const ttRoll = degToRad(state.asset.turntable_deg.roll);

    const rotY = (v: Vec3, a: number): Vec3 => ({
      x: v.x * Math.cos(a) + v.z * Math.sin(a),
      y: v.y,
      z: -v.x * Math.sin(a) + v.z * Math.cos(a),
    });
    const rotX = (v: Vec3, a: number): Vec3 => ({
      x: v.x,
      y: v.y * Math.cos(a) - v.z * Math.sin(a),
      z: v.y * Math.sin(a) + v.z * Math.cos(a),
    });
    const rotZ = (v: Vec3, a: number): Vec3 => ({
      x: v.x * Math.cos(a) - v.y * Math.sin(a),
      y: v.x * Math.sin(a) + v.y * Math.cos(a),
      z: v.z,
    });

    const toWorld = (localOff: Vec3): Vec3 => {
      const faced = rotY(localOff, facingRad);
      const centered = {
        x: lm.cx + faced.x,
        y: lm.cy + offY + faced.y,
        z: lm.cz + faced.z,
      };
      return rotY(rotX(rotZ(centered, ttRoll), ttPitch), ttYaw);
    };

    const drawWorldCurve = (pts: Vec3[], closed: boolean, alphaMul = 1.0) => {
      const count = closed ? pts.length : pts.length - 1;
      for (let i = 0; i < count; i++) {
        const p0 = pts[i];
        const p1 = pts[(i + 1) % pts.length];
        const aProj = projectFallbackPoint(p0, state, vp3d, fovRad);
        const bProj = projectFallbackPoint(p1, state, vp3d, fovRad);
        if (!aProj || !bProj) continue;
        const avgDepth = 0.5 * (aProj.camDepth + bProj.camDepth);
        const alpha = (avgDepth >= -0.02 ? 0.72 : 0.18) * alphaMul;
        ctx.strokeStyle = `rgba(226, 230, 238, ${alpha.toFixed(3)})`;
        ctx.lineWidth = avgDepth >= -0.02 ? 1.35 : 1.0;
        ctx.beginPath();
        ctx.moveTo(aProj.sx, aProj.sy);
        ctx.lineTo(bProj.sx, bProj.sy);
        ctx.stroke();
      }
    };

    const yBrow = lm.browRatio * r;
    const yNose = lm.noseRatio * r;
    const yChin = lm.chinRatio * r;

    const browRing: Vec3[] = [];
    const meridianRing: Vec3[] = [];
    for (let i = 0; i < 40; i++) {
      const th = (i / 40) * Math.PI * 2;
      browRing.push(toWorld({ x: lm.axX + Math.sin(th) * rRing, y: yBrow, z: lm.axZ + Math.cos(th) * rRing }));
      meridianRing.push(toWorld({ x: lm.axX, y: Math.cos(th) * rRing, z: lm.axZ + Math.sin(th) * rRing }));
    }
    drawWorldCurve(browRing, true);
    drawWorldCurve(meridianRing, true);

    drawWorldCurve(
      [
        toWorld({ x: lm.axX, y: yBrow, z: lm.axZ + rRing }),
        toWorld({ x: lm.axX, y: yNose, z: lm.axZ + r * 1.07 }),
        toWorld({ x: lm.axX, y: yChin, z: lm.axZ + r * 0.96 }),
      ],
      false
    );

    const sideXOff = r * 0.82;
    const sideR = r * 0.62;
    for (const sign of [-1, 1]) {
      const sxOff = lm.axX + sign * sideXOff;
      const sideOval: Vec3[] = [];
      for (let i = 0; i < 32; i++) {
        const th = (i / 32) * Math.PI * 2;
        sideOval.push(toWorld({ x: sxOff, y: yBrow + Math.cos(th) * sideR, z: lm.axZ + Math.sin(th) * sideR }));
      }
      drawWorldCurve(sideOval, true);
      drawWorldCurve(
        [
          toWorld({ x: sxOff, y: yBrow, z: lm.axZ - sideR }),
          toWorld({ x: sxOff, y: yBrow, z: lm.axZ + sideR }),
        ],
        false,
        0.85
      );
      drawWorldCurve(
        [
          toWorld({ x: sxOff, y: yBrow - sideR, z: lm.axZ }),
          toWorld({ x: sxOff, y: yBrow + sideR, z: lm.axZ }),
        ],
        false,
        0.85
      );
    }

    const emitArc = (yOff: number, rad: number, span: number, segs: number, aMul: number) => {
      const pts: Vec3[] = [];
      for (let i = 0; i <= segs; i++) {
        const ang = ((i / segs) * 2 - 1) * span;
        pts.push(toWorld({ x: lm.axX + Math.sin(ang) * rad, y: yOff, z: lm.axZ + Math.cos(ang) * rad }));
      }
      drawWorldCurve(pts, false, aMul);
    };
    emitArc(0.65 * r, rRing * 0.78, 0.78, 12, 0.85);
    emitArc(yNose, r * 1.08, 0.62, 12, 0.9);
    emitArc(yChin, r * 0.96, 0.38, 8, 0.95);
    void right;
    void camDir;
  }

  ctx.restore();
}

function resolveSlotWorldOrigin(
  slot: SceneSlotState,
  slots: SceneSlotState[],
  state: HeliodonState
): Vec3 {
  let base: Vec3 = {
    x: slot.position[0] || 0,
    y: slot.position[1] || 0,
    z: slot.position[2] || 0,
  };
  if (slot.attach_socket !== "none") {
    const hostIdx =
      slot.socket_host_slot !== null &&
      slot.socket_host_slot >= 0 &&
      slot.socket_host_slot < slots.length &&
      slot.socket_host_slot !== slot.slot_index &&
      slots[slot.socket_host_slot].enabled &&
      isHandAsset(slots[slot.socket_host_slot].asset_id)
        ? slot.socket_host_slot
        : slots.findIndex(
            (s) => s.enabled && s.slot_index !== slot.slot_index && isHandAsset(s.asset_id)
          );
    if (hostIdx >= 0) {
      const host = slots[hostIdx];
      const mirrorSign = state.asset.hand_pose.mirror_left ? -1 : 1;
      const socketOff =
        slot.attach_socket === "pinch"
          ? { x: 0.14 * mirrorSign, y: 0.18, z: 0.12 }
          : { x: 0.04 * mirrorSign, y: 0.04, z: 0.14 };
      base = {
        x: (host.position[0] || 0) + socketOff.x + (slot.position[0] || 0),
        y: (host.position[1] || 0) + socketOff.y + (slot.position[1] || 0),
        z: (host.position[2] || 0) + socketOff.z + (slot.position[2] || 0),
      };
    }
  }
  const yaw = degToRad(state.asset.turntable_deg.yaw);
  const cosY = Math.cos(yaw);
  const sinY = Math.sin(yaw);
  return {
    x: base.x * cosY + base.z * sinY,
    y: base.y,
    z: -base.x * sinY + base.z * cosY,
  };
}

function pointToSeg2d(
  px: number,
  py: number,
  ax: number,
  ay: number,
  bx: number,
  by: number
): number {
  const vx = bx - ax;
  const vy = by - ay;
  const lenSq = vx * vx + vy * vy;
  if (lenSq <= 1e-4) return Math.hypot(px - ax, py - ay);
  const t = Math.max(0, Math.min(1, ((px - ax) * vx + (py - ay) * vy) / lenSq));
  return Math.hypot(px - (ax + vx * t), py - (ay + vy * t));
}

export function hitTestFallbackSlot(
  state: HeliodonState,
  xLogical: number,
  yLogical: number,
  viewW: number,
  viewH: number,
  hasRefPhoto = false
): number {
  const vp3d = computeViewport3dRect(
    viewW,
    viewH,
    state.reference.view_mode,
    state.reference.split_pos,
    hasRefPhoto
  );
  if (xLogical < vp3d.x || xLogical > vp3d.x + vp3d.w) return -1;
  const focalMm = Math.max(16, Math.min(200, state.camera.focal_length_mm));
  const fovRad = 2 * Math.atan(12 / focalMm);
  const halfH = Math.max(0.35, state.camera.distance * Math.tan(0.5 * fovRad));
  const pxPerWorld = (vp3d.h * 0.5) / halfH;
  const slots = resolveSceneSlots(state);
  let bestSlot = -1;
  let bestDepth = -Infinity;
  for (const s of slots) {
    if (!s.enabled || !s.asset_id) continue;
    const worldPos = resolveSlotWorldOrigin(s, slots, state);
    const proj = projectFallbackPoint(worldPos, state, vp3d, fovRad);
    if (!proj) continue;
    const baseR = s.asset_id.startsWith("prop_") ? 0.34 : 0.5;
    const rPx = Math.max(16, baseR * (s.scale || 1) * pxPerWorld);
    const dist = Math.hypot(xLogical - proj.sx, yLogical - proj.sy);
    if (dist <= rPx * 1.02 && proj.camDepth > bestDepth) {
      bestDepth = proj.camDepth;
      bestSlot = s.slot_index;
    }
  }
  return bestSlot;
}

export function hitTestFallbackTransformAxis(
  state: HeliodonState,
  xLogical: number,
  yLogical: number,
  viewW: number,
  viewH: number,
  hasRefPhoto = false
): number {
  if (state.transform_mode === "none") return -1;
  const vp3d = computeViewport3dRect(
    viewW,
    viewH,
    state.reference.view_mode,
    state.reference.split_pos,
    hasRefPhoto
  );
  if (xLogical < vp3d.x || xLogical > vp3d.x + vp3d.w) return -1;
  const slots = resolveSceneSlots(state);
  const activeIdx = Math.max(0, Math.min(3, state.active_slot ?? 0));
  const active = slots[activeIdx]?.enabled ? slots[activeIdx] : slots.find((s) => s.enabled);
  if (!active) return -1;
  const focalMm = Math.max(16, Math.min(200, state.camera.focal_length_mm));
  const fovRad = 2 * Math.atan(12 / focalMm);
  const center = resolveSlotWorldOrigin(active, slots, state);
  const cProj = projectFallbackPoint(center, state, vp3d, fovRad);
  if (!cProj) return -1;

  const axisDirs: Vec3[] = [
    { x: 1, y: 0, z: 0 },
    { x: 0, y: 1, z: 0 },
    { x: 0, y: 0, z: 1 },
  ];
  let bestAxis = -1;
  let bestDist = 14;
  if (state.transform_mode === "rotate") {
    const ringR = 0.56;
    for (let ax = 0; ax < 3; ax++) {
      const n = axisDirs[ax];
      const u = Math.abs(n.x) > 0.8 ? { x: 0, y: 1, z: 0 } : { x: 1, y: 0, z: 0 };
      const v = normalize(cross(n, u));
      const uOrtho = normalize(cross(v, n));
      let prev: { sx: number; sy: number } | null = null;
      for (let s = 0; s <= 32; s++) {
        const th = (s / 32) * Math.PI * 2;
        const wp = {
          x: center.x + (uOrtho.x * Math.cos(th) + v.x * Math.sin(th)) * ringR,
          y: center.y + (uOrtho.y * Math.cos(th) + v.y * Math.sin(th)) * ringR,
          z: center.z + (uOrtho.z * Math.cos(th) + v.z * Math.sin(th)) * ringR,
        };
        const p = projectFallbackPoint(wp, state, vp3d, fovRad);
        if (p && prev) {
          const d = pointToSeg2d(xLogical, yLogical, prev.sx, prev.sy, p.sx, p.sy);
          if (d < bestDist) {
            bestDist = d;
            bestAxis = ax;
          }
        }
        prev = p;
      }
    }
    return bestAxis;
  }

  for (let ax = 0; ax < 3; ax++) {
    const tip = {
      x: center.x + axisDirs[ax].x * 0.62,
      y: center.y + axisDirs[ax].y * 0.62,
      z: center.z + axisDirs[ax].z * 0.62,
    };
    const tProj = projectFallbackPoint(tip, state, vp3d, fovRad);
    if (!tProj) continue;
    const d = pointToSeg2d(xLogical, yLogical, cProj.sx, cProj.sy, tProj.sx, tProj.sy);
    if (d < bestDist) {
      bestDist = d;
      bestAxis = ax;
    }
  }
  return bestAxis;
}

function drawFallbackTransformGizmo(
  ctx: CanvasRenderingContext2D,
  state: HeliodonState,
  vp3d: ViewportRect,
  center: Vec3,
  fovRad: number
): void {
  if (state.transform_mode === "none") return;
  const cProj = projectFallbackPoint(center, state, vp3d, fovRad);
  if (!cProj) return;
  const colors = ["#D96B6B", "#6BA87D", "#5E95B8"];
  const axisDirs: Vec3[] = [
    { x: 1, y: 0, z: 0 },
    { x: 0, y: 1, z: 0 },
    { x: 0, y: 0, z: 1 },
  ];
  ctx.save();
  ctx.beginPath();
  ctx.rect(vp3d.x, vp3d.y, vp3d.w, vp3d.h);
  ctx.clip();
  ctx.setLineDash([]);
  ctx.lineCap = "round";

  if (state.transform_mode === "rotate") {
    const ringR = 0.56;
    for (let ax = 0; ax < 3; ax++) {
      const n = axisDirs[ax];
      const u = Math.abs(n.x) > 0.8 ? { x: 0, y: 1, z: 0 } : { x: 1, y: 0, z: 0 };
      const v = normalize(cross(n, u));
      const uOrtho = normalize(cross(v, n));
      ctx.strokeStyle = colors[ax];
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      let started = false;
      for (let s = 0; s <= 40; s++) {
        const th = (s / 40) * Math.PI * 2;
        const wp = {
          x: center.x + (uOrtho.x * Math.cos(th) + v.x * Math.sin(th)) * ringR,
          y: center.y + (uOrtho.y * Math.cos(th) + v.y * Math.sin(th)) * ringR,
          z: center.z + (uOrtho.z * Math.cos(th) + v.z * Math.sin(th)) * ringR,
        };
        const p = projectFallbackPoint(wp, state, vp3d, fovRad);
        if (!p) {
          started = false;
          continue;
        }
        if (!started) {
          ctx.moveTo(p.sx, p.sy);
          started = true;
        } else {
          ctx.lineTo(p.sx, p.sy);
        }
      }
      ctx.stroke();
    }
    ctx.restore();
    return;
  }

  for (let ax = 0; ax < 3; ax++) {
    const tip = {
      x: center.x + axisDirs[ax].x * 0.62,
      y: center.y + axisDirs[ax].y * 0.62,
      z: center.z + axisDirs[ax].z * 0.62,
    };
    const tProj = projectFallbackPoint(tip, state, vp3d, fovRad);
    if (!tProj) continue;
    ctx.strokeStyle = colors[ax];
    ctx.fillStyle = colors[ax];
    ctx.lineWidth = 2.0;
    ctx.beginPath();
    ctx.moveTo(cProj.sx, cProj.sy);
    ctx.lineTo(tProj.sx, tProj.sy);
    ctx.stroke();

    if (state.transform_mode === "scale") {
      ctx.fillRect(tProj.sx - 3.5, tProj.sy - 3.5, 7, 7);
    } else {
      ctx.beginPath();
      ctx.arc(tProj.sx, tProj.sy, 3.6, 0, Math.PI * 2);
      ctx.fill();
    }
  }
  ctx.restore();
}

export function drawAnalyticalFallback(
  canvas: HTMLCanvasElement,
  state: HeliodonState,
  gizmos?: FallbackGizmoVisual,
  refPhoto?: FallbackRefPhotoSource | null,
  options?: FallbackRenderOptions
): void {
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    return;
  }
  const w = canvas.width;
  const h = canvas.height;
  ctx.clearRect(0, 0, w, h);

  const suppressOverlays = Boolean(options?.suppressOverlays);
  const hasRef = !suppressOverlays && Boolean(refPhoto) && state.reference.view_mode !== "off";
  const viewMode = hasRef ? state.reference.view_mode : "off";
  const vp3d = computeViewport3dRect(w, h, viewMode, state.reference.split_pos, hasRef);

  const grayBg = state.ui.calibrated_gray_backdrop || state.ui.theme === "editorial_light";
  ctx.fillStyle = grayBg ? "#808080" : "#1D1F24";
  ctx.fillRect(0, 0, w, h);

  if (hasRef && refPhoto && viewMode === "underlay") {
    drawRefPhotoRegion(ctx, refPhoto, { x: 0, y: 0, w, h }, state, state.reference.opacity);
  }

  const focalMm = Math.max(16, Math.min(200, state.camera.focal_length_mm));
  const fovRad = 2 * Math.atan(12 / focalMm);
  const halfH = Math.max(0.35, state.camera.distance * Math.tan(0.5 * fovRad));
  const pxPerWorld = (vp3d.h * 0.5) / halfH;
  const baseRadiusPx = Math.max(24, Math.min(Math.max(vp3d.w, vp3d.h) * 2, Math.round(0.5 * pxPerWorld)));
  const originProj = projectFallbackPoint({ x: 0, y: 0, z: 0 }, state, vp3d, fovRad);
  const originCx = Math.floor(originProj ? originProj.sx : vp3d.x + vp3d.w * 0.5);
  const originCy = Math.floor(originProj ? originProj.sy : vp3d.y + vp3d.h * 0.5);

  ctx.save();
  ctx.beginPath();
  ctx.rect(vp3d.x, vp3d.y, vp3d.w, vp3d.h);
  ctx.clip();

  if (state.asset.ground_plane_enabled) {
    ctx.save();
    const grad = ctx.createRadialGradient(
      originCx,
      originCy + baseRadiusPx * 0.92,
      baseRadiusPx * 0.2,
      originCx,
      originCy + baseRadiusPx * 0.92,
      baseRadiusPx * 2.1
    );
    grad.addColorStop(0, "rgba(24, 26, 32, 0.52)");
    grad.addColorStop(1, "rgba(24, 26, 32, 0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.ellipse(originCx, originCy + baseRadiusPx * 0.92, baseRadiusPx * 2.0, baseRadiusPx * 0.42, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  const { right, up, camDir } = getCameraBasis(state.camera.yaw_deg, state.camera.pitch_deg);
  const keyDir = sphericalToDir(
    state.lighting.lights[0]?.azimuth_deg ?? 45,
    state.lighting.lights[0]?.elevation_deg ?? 42
  );
  const blockerDir = sphericalToDir(
    state.lighting.shadow_blocker.azimuth_deg,
    state.lighting.shadow_blocker.elevation_deg
  );
  const blockerOcc =
    state.lighting.shadow_blocker.enabled &&
    dot(keyDir, blockerDir) > Math.max(0.5, 1.0 - state.lighting.shadow_blocker.size * 0.22)
      ? 0.22
      : 1.0;

  const lights = activeLights(state.lighting.lights).map((l, idx) => {
    const worldDir = sphericalToDir(l.azimuth_deg, l.elevation_deg);
    const localX = dot(worldDir, right);
    const localY = dot(worldDir, up);
    const localZ = dot(worldDir, camDir);
    const softness = Math.max(0.02, (l.area_size[0] + l.area_size[1]) * 0.08);
    return {
      lx: localX,
      ly: localY,
      lz: localZ,
      intensity: l.intensity * (idx === 0 ? blockerOcc : 1),
      color: l.color_mode === "rgb" ? ([1, 1, 1] as [number, number, number]) : kelvinToRgb01(l.kelvin),
      tint: l.tint_rgb,
      softness,
    };
  });

  const baseAlbedo = hexToRgb01(state.material.albedo_srgb);
  const sssScatter = hexToRgb01(state.material.sss_scatter_hex);
  const skyRgb = hexToRgb01(state.lighting.hemisphere.sky_hex);
  const gndRgb = hexToRgb01(state.lighting.hemisphere.ground_hex);
  const ambBase = hdriAmbientColor(state.lighting.hdri.source);
  const ambScale = state.lighting.hdri.intensity * 0.65;
  const expScale = Math.pow(2, state.lighting.exposure_ev);
  const vm = state.value_study.value_mode;
  const bias = state.value_study.notan_threshold_bias;
  const rough = Math.max(0.06, state.material.roughness);
  const specPower = Math.max(4, Math.round(90 * (1 - rough) * (1 - rough)));
  const preset = state.material.preset;
  const goboMode = state.lighting.gobo_mode;
  const goboScale = Math.max(0.25, state.lighting.gobo_scale || 1.0);
  const goboRot = degToRad(state.lighting.gobo_rotation_deg || 0);
  const goboCos = Math.cos(goboRot);
  const goboSin = Math.sin(goboRot);
  const goboSoft = Math.max(0, Math.min(1, state.lighting.gobo_softness ?? 0.25));

  const sampleFallbackGobo = (gx: number, gy: number): number => {
    if (goboMode === "off" || goboMode === "custom") return 1.0;
    const rx = (gx * goboCos - gy * goboSin) / goboScale;
    const ry = (gx * goboSin + gy * goboCos) / goboScale;
    const ss = (e0: number, e1: number, x: number) => {
      const t = Math.max(0, Math.min(1, (x - e0) / (e1 - e0 || 1e-6)));
      return t * t * (3 - 2 * t);
    };
    const feather = 0.015 + goboSoft * 0.14;
    if (goboMode === "window") {
      const mx = Math.abs(rx);
      const my = Math.abs(ry);
      const openX = ss(0.72 + feather, 0.72 - feather, mx);
      const openY = ss(0.78 + feather, 0.78 - feather, my);
      const barV = ss(0.024, 0.036 + feather * 0.25, mx);
      const barH = ss(0.024, 0.036 + feather * 0.25, my);
      return 0.05 + 0.95 * openX * openY * barV * barH;
    }
    if (goboMode === "blinds") {
      const vNorm = 0.5 - ry * 0.5;
      const phase = ((vNorm * 6.0) % 1 + 1) % 1;
      const slit =
        ss(0.16 - feather * 0.25, 0.21 + feather * 0.25, phase) *
        ss(0.74 + feather * 0.25, 0.69 - feather * 0.25, phase);
      const uNorm = rx * 0.5 + 0.5;
      const dCord = Math.min(Math.abs(uNorm - 0.22), Math.abs(uNorm - 0.78));
      const cord = 0.36 + 0.64 * ss(0.004, 0.012 + feather * 0.1, dCord);
      return 0.05 + 0.95 * slit * cord;
    }
    if (goboMode === "foliage") {
      const u = rx * 2.2;
      const v = ry * 2.2;
      const w1 = Math.sin(u * 2.4 + Math.cos(v * 1.9)) * Math.cos(v * 2.7 - u * 1.4);
      const w2 = Math.sin((u + v) * 3.8) * 0.45;
      const field = w1 + w2;
      const edge = ss(0.05 - feather * 0.9, 0.05 + feather * 0.9, field);
      return 0.08 + 0.92 * edge;
    }
    // arch (upright: dome at top ry > 0.16)
    const archW = 0.56;
    const archH = 0.62;
    const ySpring = 0.16;
    const ySill = -0.80;
    const sdOpen =
      ry >= ySpring
        ? (Math.hypot(rx / archW, (ry - ySpring) / archH) - 1.0) * 0.5 * (archW + archH)
        : Math.max(Math.abs(rx) - archW, ySill - ry);
    const open = ss(feather, -feather, sdOpen);
    return 0.05 + 0.95 * open;
  };

  const sampleFallbackMatcap = (nx: number, ny: number, nz: number, id: number): [number, number, number] => {
    const hLen = Math.hypot(0.35, 0.45, 0.85) || 1;
    const ndotl = Math.max(0, (nx * 0.35 + ny * 0.45 + nz * 0.85) / hLen);
    const rim = Math.pow(Math.max(0, 1 - nz), 2.4);
    const spec = Math.pow(Math.max(0, ndotl), id === 2 ? 48 : id === 3 ? 28 : 12);
    if (id === 1) {
      // Warm Terracotta
      const b = 0.24 + ndotl * 0.62 + rim * 0.1;
      return [b * 0.88, b * 0.48 + spec * 0.08, b * 0.35];
    }
    if (id === 2) {
      // Satin Ceramic
      const b = 0.3 + ndotl * 0.55 + rim * 0.12;
      return [b * 0.72 + spec * 0.45, b * 0.78 + spec * 0.45, b * 0.82 + spec * 0.48];
    }
    if (id === 3) {
      // Brushed Bronze
      const aniso = Math.exp(-Math.pow(ny * 4.5 - 0.6, 2)) * 0.32;
      const b = 0.14 + ndotl * 0.52 + aniso + spec * 0.38;
      return [b * 0.92, b * 0.68, b * 0.42];
    }
    // 0: Plaster Clay
    const b = 0.22 + ndotl * 0.68 + rim * 0.14 + spec * 0.08;
    return [b * 0.86, b * 0.84, b * 0.8];
  };

  const slots = resolveSceneSlots(state);
  const activeIdx = Math.max(0, Math.min(3, state.active_slot ?? 0));
  const enabledSlots = slots
    .filter((s) => s.enabled && s.asset_id)
    .map((s) => {
      const worldCenter = resolveSlotWorldOrigin(s, slots, state);
      const proj = projectFallbackPoint(worldCenter, state, vp3d, fovRad);
      return {
        slot: s,
        worldCenter,
        cx: Math.floor(proj ? proj.sx : originCx),
        cy: Math.floor(proj ? proj.sy : originCy),
        camDepth: proj ? proj.camDepth : 0,
        r: Math.max(14, Math.round(baseRadiusPx * (s.scale || 1))),
      };
    })
    .sort((a, b) => a.camDepth - b.camDepth);

  const showSelectionRim =
    !suppressOverlays && (enabledSlots.length > 1 || state.transform_mode !== "none");

  for (const item of enabledSlots) {
    const { slot, cx, cy, r } = item;
    const assetId = slot.asset_id;
    const ttYaw = degToRad(state.asset.turntable_deg.yaw + (slot.rotation_deg[1] || 0));
    const left = Math.max(vp3d.x, Math.floor(cx - r));
    const top = Math.max(vp3d.y, Math.floor(cy - r));
    const rightEdge = Math.min(vp3d.x + vp3d.w, Math.ceil(cx + r));
    const bottomEdge = Math.min(vp3d.y + vp3d.h, Math.ceil(cy + r));
    const drawW = rightEdge - left;
    const drawH = bottomEdge - top;
    if (drawW <= 4 || drawH <= 4) {
      continue;
    }

    const img = ctx.getImageData(left, top, drawW, drawH);
    const data = img.data;
    const isSelectedSlot = showSelectionRim && slot.slot_index === activeIdx;

    for (let py = 0; py < drawH; py++) {
      for (let px = 0; px < drawW; px++) {
        const rawU = (left + px - cx + 0.5) / r;
        const u = state.camera.flip_h ? -rawU : rawU;
        const v = -(top + py - cy + 0.5) / r;

        let nx = u;
        let ny = v;
        let nz = 0;
        let inside = false;
        let edgeDist = 1;

        if (assetId === "prop_pen") {
          const rotA = -0.58 + degToRad(slot.rotation_deg[2] || 0);
          const pu = u * Math.cos(rotA) - v * Math.sin(rotA);
          const pv = u * Math.sin(rotA) + v * Math.cos(rotA);
          const halfLen = 0.86;
          if (Math.abs(pv) <= halfLen) {
            const barrelW = pv < -0.52 ? Math.max(0.015, ((pv + halfLen) / 0.34) * 0.085) : 0.085;
            if (Math.abs(pu) <= barrelW) {
              inside = true;
              nx = pu / Math.max(0.02, barrelW);
              ny = pv < -0.52 ? -0.35 : 0.08;
              nz = Math.sqrt(Math.max(0.05, 1 - Math.min(0.95, nx * nx)));
              edgeDist = Math.min(barrelW - Math.abs(pu), halfLen - Math.abs(pv));
            }
          }
        } else if (assetId === "prop_cup") {
          const inBody = Math.abs(u + 0.04) <= 0.34 && Math.abs(v) <= 0.42;
          const hDist = Math.hypot((u - 0.34) / 0.16, v / 0.24);
          const inHandle = hDist >= 0.58 && hDist <= 1.0 && u >= 0.28;
          if (inBody) {
            inside = true;
            nx = ((u + 0.04) / 0.34) * 0.92;
            ny = v > 0.35 ? 0.85 : 0.05;
            nz = Math.sqrt(Math.max(0.05, 1 - Math.min(0.95, nx * nx)));
            edgeDist = Math.min(0.34 - Math.abs(u + 0.04), 0.42 - Math.abs(v));
          } else if (inHandle) {
            inside = true;
            nx = 0.55;
            ny = (v / 0.24) * 0.6;
            nz = Math.sqrt(Math.max(0.05, 1 - Math.min(0.95, nx * nx + ny * ny)));
            edgeDist = Math.min(hDist - 0.58, 1.0 - hDist);
          }
        } else if (assetId === "prop_sphere") {
          const rx = u / 0.52;
          const ry = v / 0.52;
          const rr = rx * rx + ry * ry;
          if (rr <= 1) {
            inside = true;
            nx = rx;
            ny = ry;
            nz = Math.sqrt(Math.max(0, 1 - rr));
            edgeDist = (1 - Math.sqrt(rr)) * 0.52;
          }
        } else if (isHandAsset(assetId)) {
          const mirrorSign = state.asset.hand_pose.mirror_left ? -1 : 1;
          const hu = u * mirrorSign;
          const curl = Math.max(0, Math.min(1, state.asset.hand_pose.curl || 0));
          const spread = state.asset.hand_pose.spread || 0;
          const opp = state.asset.hand_pose.thumb_opposition || 0;
          const palmDist = Math.hypot(hu / 0.34, (v + 0.2) / 0.36);
          if (palmDist <= 1) {
            inside = true;
            nx = (hu / 0.34) * 0.82;
            ny = ((v + 0.2) / 0.36) * 0.6;
            nz = Math.sqrt(Math.max(0.06, 1 - Math.min(0.94, nx * nx + ny * ny)));
            edgeDist = (1 - palmDist) * 0.34;
          } else {
            const fingerSpecs: Array<[number, number, number, number]> = [
              [-0.36 + opp * 0.22, -0.04, 0.36 - curl * 0.14, -0.45 + opp * 0.5],
              [-0.18 - spread * 0.08, 0.14, 0.68 - curl * 0.42, -0.08],
              [-0.02, 0.16, 0.74 - curl * 0.46, 0.0],
              [0.14 + spread * 0.06, 0.14, 0.66 - curl * 0.42, 0.07],
              [0.28 + spread * 0.12, 0.08, 0.52 - curl * 0.35, 0.15],
            ];
            for (const [fx, fy, flen, tilt] of fingerSpecs) {
              const dx = hu - fx;
              const dy = v - fy;
              const rx = dx * Math.cos(tilt) - dy * Math.sin(tilt);
              const ry = dx * Math.sin(tilt) + dy * Math.cos(tilt);
              if (ry >= -0.04 && ry <= flen && Math.abs(rx) <= 0.068) {
                inside = true;
                nx = (rx / 0.068) * 0.86;
                ny = 0.15;
                nz = Math.sqrt(Math.max(0.08, 1 - Math.min(0.92, nx * nx)));
                edgeDist = Math.min(0.068 - Math.abs(rx), flen - ry);
                break;
              }
            }
          }
        } else if (assetId === "proc_box") {
        if (Math.abs(u) <= 0.78 && Math.abs(v) <= 0.78) {
          inside = true;
          const rotU = u * Math.cos(ttYaw) + 0.25 * Math.sin(ttYaw);
          if (Math.abs(rotU) > 0.35) {
            nx = Math.sign(rotU) * 0.85;
            ny = 0.2;
            nz = 0.48;
          } else if (v > 0.32) {
            nx = 0;
            ny = 0.92;
            nz = 0.38;
          } else {
            nx = 0;
            ny = 0;
            nz = 1;
          }
        }
      } else if (assetId === "proc_cylinder") {
        if (Math.abs(u) <= 0.56 && Math.abs(v) <= 0.86) {
          inside = true;
          if (v > 0.72) {
            nx = 0;
            ny = 1;
            nz = 0.15;
          } else {
            nx = u / 0.56;
            ny = 0.05;
            nz = Math.sqrt(Math.max(0, 1 - nx * nx));
          }
        }
      } else if (assetId === "proc_cone") {
        if (v >= -0.82 && v <= 0.84) {
          const halfW = ((0.84 - v) / 1.66) * 0.78;
          if (Math.abs(u) <= halfW && halfW > 0.02) {
            inside = true;
            nx = (u / halfW) * 0.85;
            ny = 0.42;
            nz = Math.sqrt(Math.max(0.05, 1 - nx * nx - ny * ny));
          }
        }
      } else if (assetId === "proc_torus") {
        const dRing = Math.hypot(u, v) - 0.55;
        if (Math.abs(dRing) <= 0.27) {
          inside = true;
          const rad = Math.hypot(u, v) || 1;
          nx = (dRing / 0.27) * (u / rad);
          ny = (dRing / 0.27) * (v / rad);
          nz = Math.sqrt(Math.max(0.04, 1 - (dRing / 0.27) * (dRing / 0.27)));
        }
      } else if (assetId === "model2" || assetId === "model3" || assetId === "proc_bust_proxy") {
        const rx = u / 0.3;
        const ry = (v - 0.36) / 0.32;
        const rr = rx * rx + ry * ry;
        if (rr <= 1) {
          inside = true;
          nx = Math.round(rx * 3) / 3;
          ny = Math.round(ry * 3) / 3;
          nz = Math.sqrt(Math.max(0.05, 1 - Math.min(0.95, nx * nx + ny * ny)));
        } else if (v >= -0.08 && v < 0.36 && Math.abs(u) <= 0.24 * Math.max(0.55, (v + 0.14) / 0.5)) {
          inside = true;
          nx = (u / 0.24) * 0.85;
          ny = -0.15;
          nz = Math.sqrt(Math.max(0.08, 1 - Math.min(0.92, nx * nx)));
        } else if (v >= -0.26 && v < -0.04 && Math.abs(u) < 0.16) {
          inside = true;
          nx = (u / 0.16) * 0.85;
          ny = 0.0;
          nz = Math.sqrt(Math.max(0.08, 1 - Math.min(0.92, nx * nx)));
        } else if (v >= -0.74 && v < -0.22 && Math.abs(u) < 0.78 - Math.max(0, v + 0.22) * 0.5) {
          inside = true;
          nx = Math.round(u * 3) / 3;
          ny = 0.32;
          nz = Math.sqrt(Math.max(0.08, 1 - Math.min(0.92, nx * nx + ny * ny)));
        }
      } else if (assetId === "model4") {
        const rx = (u - 0.048) / 0.44;
        const ry = (v - 0.31) / 0.49;
        const rr = rx * rx + ry * ry;
        if (rr <= 1) {
          inside = true;
          nx = rx;
          ny = ry;
          nz = Math.sqrt(Math.max(0, 1 - rr));
        } else if (v >= -0.24 && v < 0.25 && Math.abs(u - 0.03) <= 0.34 * Math.max(0.5, (v + 0.3) / 0.55)) {
          inside = true;
          nx = ((u - 0.03) / 0.34) * 0.85;
          ny = -0.12;
          nz = Math.sqrt(Math.max(0.08, 1 - Math.min(0.92, nx * nx)));
        } else if (v >= -0.78 && v < -0.2 && Math.abs(u - 0.03) < 0.24) {
          inside = true;
          nx = ((u - 0.03) / 0.24) * 0.85;
          ny = 0.02;
          nz = Math.sqrt(Math.max(0.08, 1 - Math.min(0.92, nx * nx)));
        }
      } else if (
        assetId === "model1" ||
        assetId === "model5" ||
        assetId === "asaro_head" ||
        assetId === "proc_planar_head"
      ) {
        const rx = u / 0.52;
        const ry = (v - 0.38) / 0.58;
        const rr = rx * rx + ry * ry;
        if (rr <= 1) {
          inside = true;
          if (state.material.planar_shading || assetId === "asaro_head" || assetId === "proc_planar_head") {
            nx = Math.round(rx * 3) / 3;
            ny = Math.round(ry * 3) / 3;
            nz = Math.sqrt(Math.max(0.05, 1 - Math.min(0.95, nx * nx + ny * ny)));
          } else {
            nx = rx;
            ny = ry;
            nz = Math.sqrt(Math.max(0, 1 - rr));
          }
        } else if (v >= -0.36 && v < 0.3 && Math.abs(u) <= 0.42 * Math.max(0.52, (v + 0.44) / 0.74)) {
          inside = true;
          nx = (u / 0.42) * 0.85;
          ny = -0.15;
          nz = Math.sqrt(Math.max(0.08, 1 - Math.min(0.92, nx * nx)));
        } else if (v >= -0.88 && v < -0.26 && Math.abs(u) < 0.26) {
          inside = true;
          nx = (u / 0.26) * 0.85;
          ny = 0.04;
          nz = Math.sqrt(Math.max(0.08, 1 - Math.min(0.92, nx * nx)));
        }
      } else {
        const rx = u;
        const ry = v;
        const rr = rx * rx + ry * ry;
        if (rr <= 1) {
          inside = true;
          if (state.material.planar_shading) {
            nx = Math.round(rx * 3) / 3;
            ny = Math.round(ry * 3) / 3;
            nz = Math.sqrt(Math.max(0.05, 1 - Math.min(0.95, nx * nx + ny * ny)));
          } else {
            nx = rx;
            ny = ry;
            nz = Math.sqrt(Math.max(0, 1 - rr));
          }
        }
      }

      if (!inside) {
        continue;
      }

      let lr = 0;
      let lg = 0;
      let lb = 0;
      let keyNdotL = 0;

      if (preset === "matcap") {
        const mc = sampleFallbackMatcap(nx, ny, nz, state.material.matcap_preset_id ?? 0);
        lr = mc[0] * expScale;
        lg = mc[1] * expScale;
        lb = mc[2] * expScale;
      } else {
        lr = ambBase[0] * ambScale * baseAlbedo[0];
        lg = ambBase[1] * ambScale * baseAlbedo[1];
        lb = ambBase[2] * ambScale * baseAlbedo[2];

        if (state.lighting.hemisphere.enabled) {
          const ht = Math.max(0, Math.min(1, ny * 0.5 + 0.5));
          const hi = state.lighting.hemisphere.intensity * 0.4;
          lr += (gndRgb[0] * (1 - ht) + skyRgb[0] * ht) * baseAlbedo[0] * hi;
          lg += (gndRgb[1] * (1 - ht) + skyRgb[1] * ht) * baseAlbedo[1] * hi;
          lb += (gndRgb[2] * (1 - ht) + skyRgb[2] * ht) * baseAlbedo[2] * hi;
        }

        const goboMult = sampleFallbackGobo(
          (left + px - cx) / Math.max(1, r),
          -(top + py - cy) / Math.max(1, r)
        );

        for (let li = 0; li < lights.length; li++) {
          const l = lights[li];
          const rawDot = nx * l.lx + ny * l.ly + nz * l.lz;
          if (li === 0) {
            keyNdotL = rawDot;
          }
          let wrapped = Math.max(0, (rawDot + l.softness) / (1 + l.softness));
          let diffuseScale =
            preset === "metallic" ? 0.16 : 1 - state.material.metallic * 0.85;
          const sssWrap =
            state.material.sss_weight > 0.05
              ? Math.exp(-Math.pow(rawDot * 3.2, 2)) * 0.24 * state.material.sss_weight
              : 0;

          const hx = l.lx;
          const hy = l.ly;
          const hz = l.lz + 1;
          const hLen = Math.hypot(hx, hy, hz) || 1;
          const ndoth = Math.max(0, (nx * hx + ny * hy + nz * hz) / hLen);
          let specStrength =
            preset === "metallic" ? 0.95 : 0.18 * (1 - rough * 0.6);
          let spec = Math.pow(ndoth, specPower) * specStrength;

          if (preset === "toon") {
            const steps = Math.max(2, Math.min(6, Math.round(state.material.toon_steps || 3)));
            const tRaw = Math.max(0, rawDot);
            const band = Math.floor(tRaw * steps) / Math.max(1, steps - 1);
            const hardness = Math.max(0, Math.min(1, state.material.toon_hardness ?? 0.85));
            wrapped = band * hardness + wrapped * (1 - hardness);
            spec = ndoth > 0.9 ? 0.22 * (1 - rough * 0.5) : 0;
          } else if (preset === "hair") {
            const aniso = Math.max(0, Math.min(1, state.material.hair_anisotropy ?? 0.72));
            const strandHighlight = Math.exp(-Math.pow((ny - 0.22) * (6 + aniso * 14), 2)) * (0.28 + aniso * 0.52);
            spec = spec * 0.35 + strandHighlight * Math.max(0, rawDot + 0.15);
          } else if (preset === "cloth") {
            const sheen = Math.max(0, Math.min(1, state.material.cloth_sheen ?? 0.65));
            const graze = Math.pow(Math.max(0, 1 - nz), 2.8) * sheen * 0.55;
            spec = spec * 0.18 + graze * Math.max(0.15, wrapped);
          } else if (preset === "ceramic") {
            const coat = Math.max(0, Math.min(1, state.material.ceramic_clearcoat ?? 0.85));
            spec = spec * 0.5 + Math.pow(ndoth, 96) * 0.95 * coat;
            diffuseScale *= 0.95;
          }

          const gTerm = li === 0 ? goboMult : 1.0;
          const cR = l.color[0] * l.tint[0] * l.intensity * expScale * 0.34 * gTerm;
          const cG = l.color[1] * l.tint[1] * l.intensity * expScale * 0.34 * gTerm;
          const cB = l.color[2] * l.tint[2] * l.intensity * expScale * 0.34 * gTerm;

          lr += (baseAlbedo[0] * diffuseScale * wrapped + spec + sssWrap * sssScatter[0]) * cR;
          lg += (baseAlbedo[1] * diffuseScale * wrapped + spec + sssWrap * sssScatter[1]) * cG;
          lb += (baseAlbedo[2] * diffuseScale * wrapped + spec + sssWrap * sssScatter[2]) * cB;
        }

        const rim = Math.pow(Math.max(0, 1 - nz), 3.0) * state.material.fresnel_rim_weight * 0.55;
        lr += rim;
        lg += rim;
        lb += rim * 1.05;
      }

      lr = Math.max(0, Math.min(1, lr / (1 + lr * 0.45)));
      lg = Math.max(0, Math.min(1, lg / (1 + lg * 0.45)));
      lb = Math.max(0, Math.min(1, lb / (1 + lb * 0.45)));

      let outR = lr * 255;
      let outG = lg * 255;
      let outB = lb * 255;

      if (preset !== "matcap" && state.value_study.form_vs_cast_shadow_mode && keyNdotL < 0.04) {
        outR = outR * 0.55 + 64 * 0.45;
        outG = outG * 0.55 + 94 * 0.45;
        outB = outB * 0.55 + 132 * 0.45;
      }

      if (vm === "oklab") {
        const g = Math.round(Math.min(1, Math.max(0, okLabLuminance(lr, lg, lb))) * 255);
        outR = g;
        outG = g;
        outB = g;
      } else if (vm === "rec709") {
        const g = Math.round(Math.min(1, Math.max(0, rec709Luminance(lr, lg, lb))) * 255);
        outR = g;
        outG = g;
        outB = g;
      } else if (vm === "notan_2t" || vm === "notan_3t" || vm === "notan_5t") {
        const lum = Math.max(0, Math.min(1, okLabLuminance(lr, lg, lb) + bias));
        let q = 0.5;
        if (vm === "notan_2t") {
          q = lum < 0.5 ? 0.14 : 0.88;
        } else if (vm === "notan_3t") {
          q = lum < 0.36 ? 0.14 : lum < 0.68 ? 0.5 : 0.88;
        } else {
          q = lum < 0.22 ? 0.1 : lum < 0.4 ? 0.3 : lum < 0.58 ? 0.5 : lum < 0.76 ? 0.72 : 0.9;
        }
        const g = Math.round(q * 255);
        outR = g;
        outG = g;
        outB = g;
      } else if (vm === "silhouette") {
        outR = 230;
        outG = 232;
        outB = 236;
      }

      if (
        preset !== "matcap" &&
        state.value_study.terminator_enabled &&
        Math.abs(keyNdotL - 0.03) < 0.035
      ) {
        const tCol = hexToRgb01(state.value_study.terminator_color_hex);
        outR = outR * 0.35 + tCol[0] * 255 * 0.65;
        outG = outG * 0.35 + tCol[1] * 255 * 0.65;
        outB = outB * 0.35 + tCol[2] * 255 * 0.65;
      }

      const idx = (py * drawW + px) * 4;
      if (isSelectedSlot && (edgeDist < 0.055 || nz < 0.26)) {
        outR = outR * 0.35 + 58 * 0.65;
        outG = outG * 0.35 + 116 * 0.65;
        outB = outB * 0.35 + 138 * 0.65;
      }
      data[idx] = Math.round(outR);
      data[idx + 1] = Math.round(outG);
      data[idx + 2] = Math.round(outB);
      data[idx + 3] = 255;
    }
  }
  ctx.putImageData(img, left, top);
  }

  if (state.value_study.squint_enabled) {
    ctx.save();
    const off = document.createElement("canvas");
    off.width = vp3d.w;
    off.height = vp3d.h;
    const octx = off.getContext("2d");
    if (octx) {
      octx.drawImage(canvas, vp3d.x, vp3d.y, vp3d.w, vp3d.h, 0, 0, vp3d.w, vp3d.h);
      ctx.filter = `blur(${(state.value_study.squint_amount * 7).toFixed(1)}px)`;
      ctx.drawImage(off, vp3d.x, vp3d.y);
    }
    ctx.restore();
  }
  ctx.restore();

  if (!suppressOverlays) {
    drawFallbackGuides(ctx, state, vp3d);
    const activeItem =
      enabledSlots.find((it) => it.slot.slot_index === activeIdx) ?? enabledSlots[0];
    if (activeItem && state.transform_mode !== "none") {
      drawFallbackTransformGizmo(ctx, state, vp3d, activeItem.worldCenter, fovRad);
    }
  }

  if (hasRef && refPhoto && viewMode === "overlay") {
    drawRefPhotoRegion(ctx, refPhoto, { x: 0, y: 0, w, h }, state, state.reference.opacity);
  } else if (hasRef && refPhoto && viewMode === "diptych") {
    drawRefPhotoRegion(ctx, refPhoto, { x: 0, y: 0, w: vp3d.x, h }, state, 1.0);
    ctx.save();
    ctx.fillStyle = grayBg ? "rgba(26, 29, 34, 0.28)" : "rgba(236, 238, 240, 0.24)";
    ctx.fillRect(vp3d.x, 0, 1, h);
    ctx.restore();
  }

  if (state.ui.calibrated_gray_frame) {
    ctx.strokeStyle = "#808080";
    ctx.lineWidth = Math.max(10, Math.round(Math.min(w, h) * 0.03));
    ctx.strokeRect(
      ctx.lineWidth * 0.5,
      ctx.lineWidth * 0.5,
      w - ctx.lineWidth,
      h - ctx.lineWidth
    );
  }

  drawDiegeticGlyphs(ctx, state, vp3d, gizmos);
}
