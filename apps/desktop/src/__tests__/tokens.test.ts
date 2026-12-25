import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import {
  arcballRotateLightDir,
  projectLightToGizmo,
  sphericalToDir,
} from "../lib/fallbackRenderer";
import { computeCameraOrbitDeltaDeg } from "../lib/orbitMath";
import {
  hexToRgb255,
  hsvToRgb255,
  rgb255ToHex,
  rgbToHsv,
} from "../lib/colorUtils";
import {
  createDefaultSettings,
  findShortcutConflict,
  matchesShortcut,
  normalizeSettings,
} from "../lib/settings";
import {
  analyzeRefPhotoRgba8Fallback,
  deletePreset,
  estimateKeyFromPinsFallback,
  listPresets,
  loadPreset,
  savePresetAtomic,
} from "../lib/tauriBridge";
import {
  applyHandPresetLocal,
  computeViewport3dRect,
  createDefaultState,
  isHandAsset,
  normalizeLegacyState,
  orbitLightById,
  resetHandPoseLocal,
  supportsLoomisGuides,
  updateLightById,
} from "../types/heliodon";
import { complementaryBounceKelvin, middleTruncate } from "../lib/uiHelpers";

interface ColorTokenEntry {
  value: string;
  cssVar: string;
}

interface TokenDocument {
  themes: {
    darkStudio: {
      colors: Record<string, ColorTokenEntry>;
    };
    editorialLight: {
      colors: Record<string, ColorTokenEntry>;
    };
  };
}

const repoRoot = path.resolve(__dirname, "../../../..");

function extractBlock(css: string, selector: string): string {
  const start = css.indexOf(selector);
  expect(start).toBeGreaterThanOrEqual(0);
  const braceStart = css.indexOf("{", start);
  const braceEnd = css.indexOf("}", braceStart);
  return css.slice(braceStart, braceEnd + 1);
}

describe("Heliodon Desktop Design Tokens, Gizmos & Interactive State", () => {
  it("matches design/DESIGN_TOKENS.json 1:1 for Dark Studio & Editorial Light", () => {
    const jsonPath = path.join(repoRoot, "design", "DESIGN_TOKENS.json");
    const tokensCssPath = path.join(repoRoot, "apps", "desktop", "src", "tokens.css");
    const stylesCssPath = path.join(repoRoot, "apps", "desktop", "src", "styles.css");

    const tokens = JSON.parse(fs.readFileSync(jsonPath, "utf8")) as TokenDocument;
    const tokensCss = fs.readFileSync(tokensCssPath, "utf8");
    const stylesCss = fs.readFileSync(stylesCssPath, "utf8");

    const darkBlock = extractBlock(tokensCss, '[data-theme="dark_studio"]');
    const lightBlock = extractBlock(tokensCss, '[data-theme="editorial_light"]');

    for (const entry of Object.values(tokens.themes.darkStudio.colors)) {
      const cssDecl = `${entry.cssVar}: ${entry.value};`;
      expect(darkBlock.toLowerCase()).toContain(cssDecl.toLowerCase());
    }

    for (const entry of Object.values(tokens.themes.editorialLight.colors)) {
      const cssDecl = `${entry.cssVar}: ${entry.value};`;
      expect(lightBlock.toLowerCase()).toContain(cssDecl.toLowerCase());
    }

    expect(tokensCss.toLowerCase()).not.toContain("#000000");
    expect(stylesCss.toLowerCase()).not.toContain("#000000");
    expect(stylesCss).not.toContain("stroke-dasharray");
    expect(stylesCss).not.toContain(".gizmo-orbit-ring");
    expect(stylesCss).not.toContain(".gizmo-pill");
    expect(stylesCss).toContain("radial-gradient(");
    expect(stylesCss).toContain(".folder-deck:has(");
    expect(stylesCss).toContain("scrollbar-width: none");
    expect(stylesCss).not.toContain("999px");
    expect(stylesCss).toContain(".theme-switching");
    expect(stylesCss).toContain("scale: 0.97");
    expect(stylesCss).not.toContain(".munsell-ruler");
    expect(tokensCss).toContain('@font-face');
    expect(tokensCss).toContain('font-family: "Inter"');
  });

  it("keeps contracts/preset_schema.json synced with Wave 1A state_schema.json enums & upgrades legacy state", () => {
    const presetSchema = JSON.parse(
      fs.readFileSync(path.join(repoRoot, "contracts", "preset_schema.json"), "utf8")
    ) as {
      $defs: {
        presetFile: { properties: Record<string, { $ref?: string }> };
      };
    };
    const stateSchema = JSON.parse(
      fs.readFileSync(path.join(repoRoot, "contracts", "state_schema.json"), "utf8")
    ) as {
      properties: {
        lighting: { properties: { gobo_mode: { enum: string[] } } };
        material: { properties: { preset: { enum: string[] } } };
      };
    };

    expect(presetSchema.$defs.presetFile.properties.lighting.$ref).toBe(
      "./state_schema.json#/properties/lighting"
    );
    expect(presetSchema.$defs.presetFile.properties.material.$ref).toBe(
      "./state_schema.json#/properties/material"
    );
    expect(stateSchema.properties.lighting.properties.gobo_mode.enum).toEqual(
      expect.arrayContaining(["off", "window", "blinds", "foliage", "arch", "custom"])
    );
    expect(stateSchema.properties.material.properties.preset.enum).toEqual(
      expect.arrayContaining([
        "matte_clay",
        "skin_sss",
        "metallic",
        "fresnel",
        "toon",
        "hair",
        "cloth",
        "ceramic",
        "matcap",
        "custom",
      ])
    );

    const legacy = createDefaultState() as unknown as Record<string, unknown>;
    delete (legacy.lighting as Record<string, unknown>).gobo_mode;
    delete (legacy.material as Record<string, unknown>).toon_steps;
    delete (legacy.value_study as Record<string, unknown>).form_vs_cast_shadow_mode;
    const upgraded = normalizeLegacyState(legacy as unknown as ReturnType<typeof createDefaultState>);
    expect(upgraded.lighting.gobo_mode).toBe("off");
    expect(upgraded.lighting.warm_key_cool_bounce_lock).toBe(false);
    expect(upgraded.material.toon_steps).toBe(3);
    expect(upgraded.material.matcap_preset_id).toBe(0);
    expect(upgraded.value_study.form_vs_cast_shadow_mode).toBe(false);

    expect(complementaryBounceKelvin(3400)).toBe(7138);
    expect(complementaryBounceKelvin(5500)).toBe(5500);
    expect(complementaryBounceKelvin(7500)).toBe(3800);
    expect(middleTruncate("asaro_head_v2_final_sculpt.glb", 22)).toBe("asaro_head_v2…ulpt.glb");
  });

  it("defaults to Simple mode, Dark Studio, always-visible gizmos, proc_sphere, and kelvin color_mode", () => {
    const state = createDefaultState();
    expect(state.schema_version).toBe(1);
    expect(state.ui.mode).toBe("simple");
    expect(state.ui.theme).toBe("dark_studio");
    expect(state.ui.gizmos_auto_hide).toBe(false);
    expect(state.asset.asset_id).toBe("proc_sphere");
    expect(state.lighting.lights.length).toBeGreaterThanOrEqual(1);
    expect(state.lighting.lights[0].color_mode).toBe("kelvin");
  });

  it("preserves RGB light mode across state normalization and validates settings & shortcut conflicts", () => {
    const base = createDefaultState();
    const rgbModified = {
      ...base,
      lighting: {
        ...base.lighting,
        lights: [
          {
            ...base.lighting.lights[0],
            color_mode: "rgb" as const,
            tint_rgb: [0.2, 0.5, 0.9] as [number, number, number],
          },
        ],
      },
    };
    const norm = normalizeLegacyState(rgbModified);
    expect(norm.lighting.lights[0].color_mode).toBe("rgb");
    expect(norm.lighting.lights[0].tint_rgb).toEqual([0.2, 0.5, 0.9]);

    const defSettings = createDefaultSettings();
    expect(defSettings.gizmosAlwaysVisible).toBe(true);
    expect(defSettings.maxModelTris).toBe(45000);
    expect(defSettings.renderResolutionCap).toBe(1920);
    expect(defSettings.lowMemoryMode).toBe(false);
    expect(defSettings.invertOrbitX).toBe(false);
    const clamped = normalizeSettings({
      compactOpacity: 0.1,
      theme: "editorial_light",
      renderResolutionCap: 1600,
      lowMemoryMode: true,
      invertOrbitX: true,
    });
    expect(clamped.compactOpacity).toBe(0.25);
    expect(clamped.theme).toBe("editorial_light");
    expect(clamped.renderResolutionCap).toBe(1600);
    expect(clamped.lowMemoryMode).toBe(true);
    expect(clamped.invertOrbitX).toBe(true);
    const fallbackCap = normalizeSettings({
      renderResolutionCap: 9999 as unknown as 1920,
      invertOrbitX: "yes" as unknown as boolean,
    });
    expect(fallbackCap.renderResolutionCap).toBe(1920);
    expect(fallbackCap.invertOrbitX).toBe(false);

    const syntheticCtrlZ = {
      key: "z",
      ctrlKey: true,
      metaKey: false,
      shiftKey: false,
      altKey: false,
    } as KeyboardEvent;
    expect(matchesShortcut(syntheticCtrlZ, "Ctrl+Z")).toBe(true);
    expect(matchesShortcut(syntheticCtrlZ, "Ctrl+Y")).toBe(false);

    const conflict = findShortcutConflict(defSettings.shortcuts, "undo", "G");
    expect(conflict).toBe("toggleGizmos");

    const [r, g, b] = hexToRgb255("#3A748A");
    const [h, s, v] = rgbToHsv(r, g, b);
    const [rr, gg, bb] = hsvToRgb255(h, s, v);
    expect(rgb255ToHex(rr, gg, bb)).toBe("#3A748A");
  });

  it("projects spherical lights cleanly and orbits selected non-key lights without clobbering key", () => {
    const base = createDefaultState();
    const withRim = {
      ...base,
      lighting: {
        ...base.lighting,
        lights: [
          ...base.lighting.lights,
          {
            ...base.lighting.lights[0],
            id: "rim_2",
            kind: "rim" as const,
            azimuth_deg: -135,
            elevation_deg: 25,
            intensity: 1.7,
          },
        ],
      },
    };

    const moved = orbitLightById(withRim, "rim_2", 30, 15);
    expect(moved.lighting.lights[0].azimuth_deg).toBe(45);
    expect(moved.lighting.lights[1].azimuth_deg).toBe(-105);
    expect(moved.lighting.lights[1].elevation_deg).toBe(40);

    const updated = updateLightById(moved, "rim_2", { intensity: 2.5, muted: true });
    expect(updated.lighting.lights[1].intensity).toBe(2.5);
    expect(updated.lighting.lights[1].muted).toBe(true);
    expect(updated.lighting.lights[0].muted).toBe(false);

    const gizmo = projectLightToGizmo(
      updated.lighting.lights[0],
      0,
      0,
      500,
      400,
      200
    );
    expect(Number.isFinite(gizmo.xPx)).toBe(true);
    expect(Number.isFinite(gizmo.yPx)).toBe(true);
    expect(gizmo.xPx).toBeGreaterThan(500);
    expect(gizmo.yPx).toBeLessThan(400);

    const flipped = projectLightToGizmo(
      updated.lighting.lights[0],
      0,
      0,
      500,
      400,
      200,
      true
    );
    expect(flipped.xPx).toBeLessThan(500);

    const poleDir = sphericalToDir(0, 82);
    const swept = arcballRotateLightDir(poleDir, 0, 0, 0, -0.1, false);
    expect(swept.z).toBeLessThan(0.2);

    const legacy = { ...createDefaultState() };
    // Verify legacy presets without Wave 1 fields normalize cleanly.
    delete (legacy.camera as { slots?: unknown }).slots;
    const norm = normalizeLegacyState(legacy);
    expect(norm.camera.slots.length).toBe(3);
  });

  it("persists presets cleanly in browser fallback storage", async () => {
    const store = new Map<string, string>();
    Object.defineProperty(globalThis, "localStorage", {
      value: {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => store.set(k, v),
      },
      configurable: true,
    });

    const state = createDefaultState();
    const id = await savePresetAtomic("Figma Studio", "custom", state);
    const items = await listPresets();
    expect(items.length).toBe(1);
    expect(items[0].name).toBe("Figma Studio");

    const loaded = await loadPreset(id);
    expect(loaded?.id).toBe(id);

    await deletePreset(id);
    expect((await listPresets()).length).toBe(0);
  });

  it("computes horizontal camera orbit deltas matching Android parity, Flip H, and invertOrbitX", () => {
    // Default (flipH=false, invertOrbitX=false): right drag turns model front right (negative yaw)
    expect(computeCameraOrbitDeltaDeg(100, 100, false, false)).toEqual({
      deltaYawDeg: -45,
      deltaPitchDeg: 35,
    });
    // Mirrored (flipH=true, invertOrbitX=false): right drag flips yaw sign to +45
    expect(computeCameraOrbitDeltaDeg(100, 100, true, false)).toEqual({
      deltaYawDeg: 45,
      deltaPitchDeg: 35,
    });
    // Inverted (flipH=false, invertOrbitX=true): right drag flips yaw sign to +45
    expect(computeCameraOrbitDeltaDeg(100, 100, false, true)).toEqual({
      deltaYawDeg: 45,
      deltaPitchDeg: 35,
    });
    // Mirrored + Inverted (flipH=true, invertOrbitX=true): signs cancel back to -45
    expect(computeCameraOrbitDeltaDeg(100, 100, true, true)).toEqual({
      deltaYawDeg: -45,
      deltaPitchDeg: 35,
    });
  });

  it("hydrates legacy state without hand_pose and applies hand presets while preserving mirror_left", () => {
    expect(isHandAsset("hand_right")).toBe(true);
    expect(isHandAsset("model1")).toBe(false);

    const legacy = createDefaultState();
    delete (legacy.asset as { hand_pose?: unknown }).hand_pose;
    const norm = normalizeLegacyState(legacy);
    expect(norm.asset.hand_pose.anatomical_limits).toBe(true);
    expect(norm.asset.hand_pose.mirror_left).toBe(false);
    expect(norm.asset.hand_pose.fingers.length).toBe(5);

    const mirrored = { ...norm.asset.hand_pose, mirror_left: true, anatomical_limits: false };
    const fist = applyHandPresetLocal(mirrored, "fist");
    expect(fist.curl).toBeGreaterThan(0.9);
    expect(fist.thumb_opposition).toBeGreaterThan(0.45);
    expect(fist.fingers[0].mcp_deg).toBe(0);
    expect(fist.fingers[0].splay).toBe(-2);
    expect(fist.fingers[0].twist).toBe(-4);
    expect(fist.mirror_left).toBe(true);
    expect(fist.anatomical_limits).toBe(false);

    const pinch = applyHandPresetLocal(mirrored, "pinch");
    expect(pinch.thumb_opposition).toBeGreaterThan(0.6);
    expect(pinch.fingers[0].dip_deg).toBe(28);
    expect(pinch.fingers[1].curl).toBeCloseTo(0.24, 4);
    expect(pinch.mirror_left).toBe(true);
    expect(pinch.anatomical_limits).toBe(false);

    const reset = resetHandPoseLocal(fist);
    expect(reset.curl).toBe(0);
    expect(reset.mirror_left).toBe(true);
    expect(reset.anatomical_limits).toBe(false);
  });

  it("supports Wave 1B Guides, Viewport 3D Diptych rect, Ref analysis, and Pin H/S without double-mirror", () => {
    const schema = JSON.parse(
      fs.readFileSync(path.join(repoRoot, "contracts", "state_schema.json"), "utf8")
    ) as {
      properties: {
        guides: { properties: { perspective_grid_mode: { enum: string[] } } };
        reference: { properties: { view_mode: { enum: string[] } } };
      };
    };
    expect(schema.properties.guides.properties.perspective_grid_mode.enum).toEqual(
      expect.arrayContaining(["off", "horizon", "grid_1p", "grid_2p"])
    );
    expect(schema.properties.reference.properties.view_mode.enum).toEqual(
      expect.arrayContaining(["off", "underlay", "overlay", "diptych"])
    );

    const legacy = createDefaultState() as unknown as Record<string, unknown>;
    delete legacy.guides;
    delete legacy.reference;
    const upgraded = normalizeLegacyState(legacy as unknown as ReturnType<typeof createDefaultState>);
    expect(upgraded.guides.loomis_guides_enabled).toBe(false);
    expect(upgraded.guides.perspective_grid_mode).toBe("off");
    expect(upgraded.guides.grid_opacity).toBeCloseTo(0.28, 4);
    expect(upgraded.reference.view_mode).toBe("off");
    expect(upgraded.reference.split_pos).toBe(0.5);
    expect(upgraded.reference.lock_pan_zoom).toBe(true);

    expect(supportsLoomisGuides("model1")).toBe(true);
    expect(supportsLoomisGuides("model2")).toBe(true);
    expect(supportsLoomisGuides("model4")).toBe(true);
    expect(supportsLoomisGuides("proc_sphere")).toBe(true);
    expect(supportsLoomisGuides("custom_bust_v1")).toBe(true);
    expect(supportsLoomisGuides("hand_right")).toBe(false);
    expect(supportsLoomisGuides("proc_box")).toBe(false);
    expect(supportsLoomisGuides("proc_cylinder")).toBe(false);

    expect(computeViewport3dRect(1000, 700, "off", 0.5, true)).toEqual({
      x: 0,
      y: 0,
      w: 1000,
      h: 700,
    });
    expect(computeViewport3dRect(1000, 700, "diptych", 0.5, false)).toEqual({
      x: 0,
      y: 0,
      w: 1000,
      h: 700,
    });
    expect(computeViewport3dRect(1000, 700, "diptych", 0.5, true)).toEqual({
      x: 500,
      y: 0,
      w: 500,
      h: 700,
    });
    expect(computeViewport3dRect(1000, 700, "diptych", 0.05, true)).toEqual({
      x: 200,
      y: 0,
      w: 800,
      h: 700,
    });

    // Pin H / S raw UV + Flip H single-mirror + Front/Rim
    const stNormal = createDefaultState();
    stNormal.camera.yaw_deg = 0;
    stNormal.camera.pitch_deg = 0;
    stNormal.camera.flip_h = false;
    const estFront = estimateKeyFromPinsFallback(stNormal, 0.75, 0.35, 0.25, 0.65, false);
    expect(estFront.azimuthDeg).toBeGreaterThan(10);
    const estRim = estimateKeyFromPinsFallback(stNormal, 0.75, 0.35, 0.25, 0.65, true);
    expect(estRim.azimuthDeg).toBeGreaterThan(90);

    const stFlipped = { ...stNormal, camera: { ...stNormal.camera, flip_h: true } };
    const estFlipped = estimateKeyFromPinsFallback(stFlipped, 0.75, 0.35, 0.25, 0.65, false);
    expect(estFlipped.azimuthDeg).toBeLessThan(-10);

    // Ref lighting fallback analysis contrast & low-confidence
    const splitBuf = new Uint8ClampedArray(64 * 64 * 4);
    const flatBuf = new Uint8ClampedArray(64 * 64 * 4);
    for (let y = 0; y < 64; y++) {
      for (let x = 0; x < 64; x++) {
        const i = (y * 64 + x) * 4;
        const rgb = y < 32 ? [242, 208, 172] : [36, 46, 72];
        splitBuf[i] = rgb[0];
        splitBuf[i + 1] = rgb[1];
        splitBuf[i + 2] = rgb[2];
        splitBuf[i + 3] = 255;

        flatBuf[i] = 128;
        flatBuf[i + 1] = 128;
        flatBuf[i + 2] = 128;
        flatBuf[i + 3] = 255;
      }
    }
    const splitAnalysis = analyzeRefPhotoRgba8Fallback(splitBuf, 64, 64);
    expect(splitAnalysis.confidence).toBeGreaterThanOrEqual(0.25);
    expect(splitAnalysis.key_kelvin).toBeLessThan(5500);

    const flatAnalysis = analyzeRefPhotoRgba8Fallback(flatBuf, 64, 64);
    expect(flatAnalysis.confidence).toBeLessThan(0.25);
  });

  it("maps Wave 2 multi-slot state, prop defaults, W/E/X shortcuts, and custom poses fallback cleanly", async () => {
    const {
      PROP_MODELS,
      createEmptySceneSlot,
      normalizeLegacyState,
      resolveSceneSlots,
      slotShortLabel,
    } = await import("../types/heliodon");
    const { createDefaultShortcuts } = await import("../lib/settings");
    const {
      deleteCustomHandPose,
      listCustomHandPoses,
      saveCustomHandPose,
    } = await import("../lib/tauriBridge");

    const base = createDefaultState() as unknown as Record<string, unknown>;
    delete base.scene_slots;
    delete base.active_slot;
    delete base.transform_mode;
    const upgraded = normalizeLegacyState(base as unknown as ReturnType<typeof createDefaultState>);
    expect(upgraded.active_slot).toBe(0);
    expect(upgraded.transform_mode).toBe("none");
    const slots = resolveSceneSlots(upgraded);
    expect(slots).toHaveLength(4);
    expect(slots[0].asset_id).toBe(upgraded.asset.asset_id);
    expect(slots[0].enabled).toBe(true);
    expect(slots[1].enabled).toBe(false);
    expect(createEmptySceneSlot(1).enabled).toBe(false);
    expect(slotShortLabel("prop_cup")).toBe("Cup");
    expect(PROP_MODELS.map((p) => p.id)).toEqual(["prop_pen", "prop_sphere", "prop_cup"]);

    const sc = createDefaultShortcuts();
    expect(sc.transformMove).toBe("W");
    expect(sc.transformRotate).toBe("E");
    expect(sc.transformScale).toBe("X");
    const preserved = [
      sc.toggleGizmos,
      sc.resetCamera,
      sc.soloLight,
      sc.toggleTerminator,
      sc.toggleSquint,
      sc.flipH,
    ];
    expect(new Set([...preserved, sc.transformMove, sc.transformRotate, sc.transformScale]).size).toBe(9);

    const saved = await saveCustomHandPose("Pinch Study", upgraded.asset.hand_pose);
    expect(saved.name).toBe("Pinch Study");
    const listed = await listCustomHandPoses();
    expect(listed.some((p) => p.id === saved.id)).toBe(true);
    await deleteCustomHandPose(saved.id);
    const afterDelete = await listCustomHandPoses();
    expect(afterDelete.some((p) => p.id === saved.id)).toBe(false);
  });
});
