//! Wave 1A (`v0.2.0-a`) Turn 1 automated verification tests.

use std::io::Cursor;

use formcore::capability::{CapabilityTier, SurfaceTargetProfile, TierConfig};
use formcore::mesh::{FormMesh, FormVertex};
use formcore::png_card::{crc32_ieee, HELIODON_PNG_ITXT_KEYWORD, MAX_PNG_ITXT_PAYLOAD_BYTES};
use formcore::state::{
    CameraSlot, GoboMode, LightColorMode, LightEntry, LightKind, MaterialPreset, ProjectionMode,
    ValueMode,
};
use formcore::storage::PresetFile;
use formcore::{
    encode_rgba8_png, encode_rgba8_png_with_state, parse_png_heliodon_state,
    parse_png_heliodon_state_with_fallback, FormCoreEngine, HeadlessConfig, HeliodonState,
    RenderedFrame, StateController,
};
use wgpu::TextureFormat;

fn pixel(frame: &RenderedFrame, x: u32, y: u32) -> [u8; 4] {
    let idx = ((y * frame.width + x) * 4) as usize;
    [
        frame.rgba8[idx],
        frame.rgba8[idx + 1],
        frame.rgba8[idx + 2],
        frame.rgba8[idx + 3],
    ]
}

fn luma_u8(px: [u8; 4]) -> f64 {
    0.2126 * px[0] as f64 + 0.7152 * px[1] as f64 + 0.0722 * px[2] as f64
}

fn make_receiver_and_occluder_mesh(occluder_y: f32) -> FormMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    // Receiver quad at y = -0.45 covering [-0.48, 0.48]^2, normal +Y.
    let ry = -0.45_f32;
    let r = 0.48_f32;
    let base_r = vertices.len() as u32;
    for (x, z, u, v) in [
        (-r, -r, 0.0, 0.0),
        (-r, r, 0.0, 1.0),
        (r, r, 1.0, 1.0),
        (r, -r, 1.0, 0.0),
    ] {
        vertices.push(FormVertex::new(
            [x, ry, z],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0, 1.0],
            [u, v],
        ));
    }
    indices.extend_from_slice(&[base_r, base_r + 1, base_r + 2, base_r, base_r + 2, base_r + 3]);

    // Occluder quad at x in [0.22, 0.48], z in [-0.40, 0.40] casting a left-facing shadow edge onto receiver x < 0.22.
    let base_o = vertices.len() as u32;
    for (x, z, u, v) in [
        (0.22, -0.40, 0.0, 0.0),
        (0.22, 0.40, 0.0, 1.0),
        (0.48, 0.40, 1.0, 1.0),
        (0.48, -0.40, 1.0, 0.0),
    ] {
        vertices.push(FormVertex::new(
            [x, occluder_y, z],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0, 1.0],
            [u, v],
        ));
    }
    indices.extend_from_slice(&[base_o, base_o + 1, base_o + 2, base_o, base_o + 2, base_o + 3]);

    FormMesh::new("pcss_test_rig", vertices, indices)
}

#[test]
fn test_gobo_stable_under_4slot_bbox_change() {
    let tier = TierConfig {
        tier: CapabilityTier::Tier1High,
        hdr_format: TextureFormat::Rgba16Float,
        shadow_map_size: 2048,
        ibl_resolution: (256, 128),
    };

    let mut state_compact = HeliodonState::default();
    state_compact.apply_classic_preset("classic_rembrandt").unwrap();
    state_compact.lighting.gobo_mode = GoboMode::Window;
    state_compact.lighting.gobo_scale = 1.0;
    state_compact.lighting.gobo_softness = 0.15;
    state_compact.lighting.hdri.intensity = 0.0;
    state_compact.asset.ground_plane_enabled = false;

    let mut state_expanded = state_compact.clone();
    state_expanded.asset.ground_plane_enabled = true;

    let rig_compact = StateController::build_light_rig_uniforms_from(&state_compact, &tier);
    let rig_expanded = StateController::build_light_rig_uniforms_from(&state_expanded, &tier);

    // Shadow frustum changes when scene expands, but Gobo projection MUST stay bit-identical.
    assert_ne!(
        rig_compact.key_light_view_proj, rig_expanded.key_light_view_proj,
        "key_light_view_proj should expand with ground plane / extra slots"
    );
    assert_eq!(
        rig_compact.gobo_proj, rig_expanded.gobo_proj,
        "gobo_proj must remain invariant under scene bbox expansion"
    );
    assert_eq!(rig_compact.gobo_params, rig_expanded.gobo_params);

    // Rendered center-sphere Gobo pattern pixels must stay stable across frustum expansion
    // while differing clearly from GoboMode::Off.
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let frame_compact = engine.render_to_rgba8(&state_compact, 192, 192, false).unwrap();
    let frame_expanded = engine.render_to_rgba8(&state_expanded, 192, 192, false).unwrap();

    let mut state_off = state_compact.clone();
    state_off.lighting.gobo_mode = GoboMode::Off;
    let frame_off = engine.render_to_rgba8(&state_off, 192, 192, false).unwrap();

    let mut max_expand_diff = 0.0_f64;
    let mut max_gobo_contrast = 0.0_f64;
    for y in 66..126_u32 {
        for x in 66..126_u32 {
            let l_comp = luma_u8(pixel(&frame_compact, x, y));
            let l_exp = luma_u8(pixel(&frame_expanded, x, y));
            let l_off = luma_u8(pixel(&frame_off, x, y));
            max_expand_diff = max_expand_diff.max((l_comp - l_exp).abs());
            max_gobo_contrast = max_gobo_contrast.max((l_off - l_comp).abs());
        }
    }
    assert!(
        max_expand_diff <= 2.0,
        "Gobo pattern shifted on subject when shadow bbox expanded: max diff {max_expand_diff:.2}"
    );
    assert!(
        max_gobo_contrast > 18.0,
        "Window Gobo should modulate subject lighting markedly (>18 LSB), got {max_gobo_contrast:.2}"
    );
}

#[test]
fn test_pcss_contact_shadow_monotonicity() {
    let mut engine_t1 = FormCoreEngine::new_headless(HeadlessConfig {
        profile: SurfaceTargetProfile::DesktopOrKrita,
        force_tier2: false,
        msaa_enabled: Some(false),
        ..Default::default()
    })
    .expect("Tier 1 headless GPU");
    assert_eq!(engine_t1.tier().tier, CapabilityTier::Tier1High);

    let mut state = HeliodonState::default();
    state.asset.asset_id = "pcss_test_rig".to_string();
    state.lighting.hdri.intensity = 0.0;
    state.lighting.lights[0].azimuth_deg = 90.0;
    state.lighting.lights[0].elevation_deg = 45.0;
    state.lighting.lights[0].intensity = 3.2;
    state.lighting.lights[0].area_size = [1.4, 1.4];
    state.lighting.lights[0].casts_shadow = true;
    state.camera.yaw_deg = 0.0;
    state.camera.pitch_deg = 89.0;
    state.camera.distance = 2.6;
    state.camera.focal_length_mm = 50;
    state.camera.target = [0.0, -0.45, 0.0];
    state.material.preset = MaterialPreset::MatteClay;
    state.material.albedo_srgb = "#D8D4CE".to_string();

    let near_mesh = make_receiver_and_occluder_mesh(-0.40);
    engine_t1.set_mesh(&near_mesh).unwrap();
    let near_frame = engine_t1.render_to_rgba8(&state, 256, 256, false).unwrap();

    let far_mesh = make_receiver_and_occluder_mesh(-0.15);
    engine_t1.set_mesh(&far_mesh).unwrap();
    let far_frame = engine_t1.render_to_rgba8(&state, 256, 256, false).unwrap();

    // Scanline y = 128 across x in [48, 166] stays strictly on the unobstructed receiver (left of occluder x >= 0.22)
    // and crosses the cast shadow edge cleanly for both near (x ~ 0.17) and far (x ~ -0.08) occluder heights.
    let measure_edge = |frame: &RenderedFrame| -> (f64, usize) {
        let y = 128_u32;
        let mut lumas = Vec::new();
        for x in 48..166_u32 {
            let px = pixel(frame, x, y);
            lumas.push(luma_u8(px));
        }
        let min_l = lumas.iter().copied().fold(f64::INFINITY, f64::min);
        let max_l = lumas.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        assert!(max_l > min_l + 25.0, "expected clear shadow edge across receiver: min={min_l:.1}, max={max_l:.1}");

        let mut max_slope = 0.0_f64;
        for w in lumas.windows(2) {
            max_slope = max_slope.max((w[0] - w[1]).abs());
        }
        let lo = min_l + 0.15 * (max_l - min_l);
        let hi = min_l + 0.85 * (max_l - min_l);
        let transition_px = lumas.iter().filter(|&&v| v > lo && v < hi).count();
        (max_slope, transition_px)
    };

    let (near_slope, near_width) = measure_edge(&near_frame);
    let (far_slope, far_width) = measure_edge(&far_frame);
    assert!(
        near_slope > far_slope && far_width >= near_width,
        "PCSS-Lite should produce sharper near contact shadow (slope={near_slope:.2}, width={near_width}) than far shadow (slope={far_slope:.2}, width={far_width})"
    );

    // Tier 2 (512^2 fixed 16-tap IGN Vogel PCF fallback) must also render cleanly.
    let mut engine_t2 = FormCoreEngine::new_headless(HeadlessConfig {
        profile: SurfaceTargetProfile::Android,
        force_tier2: true,
        ..Default::default()
    })
    .expect("Tier 2 headless GPU");
    engine_t2.set_mesh(&far_mesh).unwrap();
    let t2_frame = engine_t2.render_to_rgba8(&state, 160, 160, false).unwrap();
    assert_eq!(t2_frame.tier_level, 2);
}

#[test]
fn test_toon_terminator_alignment() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();
    state.material.preset = MaterialPreset::Toon;
    state.material.toon_steps = 3;
    state.material.toon_hardness = 0.92;
    state.value_study.terminator_enabled = false;

    let off = engine.render_to_rgba8(&state, 256, 256, false).unwrap();
    state.value_study.terminator_enabled = true;
    let on = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    // Lit upper-right quadrant (N.L > 0.35) must not exhibit false Terminator lines (< 0.5%).
    let mut lit_px = 0_u32;
    let mut false_term = 0_u32;
    for y in 82..118_u32 {
        for x in 134..168_u32 {
            let a = pixel(&off, x, y);
            let b = pixel(&on, x, y);
            if luma_u8(a) > 45.0 {
                lit_px += 1;
                if (b[2] as i32 - a[2] as i32) > 25 && b[2] > b[0] {
                    false_term += 1;
                }
            }
        }
    }
    assert!(lit_px > 400);
    let false_pct = (false_term as f64 / lit_px as f64) * 100.0;
    assert!(
        false_pct < 0.5,
        "Toon + Terminator produced false positives on lit faces: {false_term}/{lit_px} ({false_pct:.2}%)"
    );

    // Terminator line must appear along the Toon shadow boundary.
    let mut term_px = 0_u32;
    for y in 52..204_u32 {
        for x in 52..204_u32 {
            let a = pixel(&off, x, y);
            let b = pixel(&on, x, y);
            if (b[2] as i32 - a[2] as i32) > 25 && b[2] > b[0] {
                term_px += 1;
            }
        }
    }
    assert!(term_px >= 35, "expected >=35 terminator pixels on Toon sphere, got {term_px}");

    // Notan 3T + Toon must render cleanly without crashing or blanking.
    state.value_study.value_mode = ValueMode::Notan3t;
    let notan_toon = engine.render_to_rgba8(&state, 192, 192, false).unwrap();
    assert_eq!(pixel(&notan_toon, 96, 96)[3], 255);
}

#[test]
fn test_png_itxt_state_roundtrip() {
    let mut state = HeliodonState::default();
    state.asset.asset_id = "proc_planar_head".to_string();
    state.lighting.gobo_mode = GoboMode::Blinds;
    state.lighting.gobo_scale = 1.45;
    state.lighting.gobo_rotation_deg = 22.5;
    state.lighting.gobo_softness = 0.4;
    state.lighting.warm_key_cool_bounce_lock = true;
    state.sync_warm_key_cool_bounce();
    state.material.preset = MaterialPreset::Toon;
    state.material.toon_steps = 4;
    state.material.toon_hardness = 0.90;
    state.value_study.form_vs_cast_shadow_mode = true;

    let rgba = vec![128_u8; 8 * 8 * 4];
    let card_png = encode_rgba8_png_with_state(8, 8, &rgba, &state).unwrap();
    let parsed = parse_png_heliodon_state(&card_png).expect("iTXt state should parse");
    assert_eq!(parsed, state);

    // Missing user asset_id falls back cleanly to proc_sphere / proc_planar_head.
    let mut missing_asset_state = state.clone();
    missing_asset_state.asset.asset_id = "missing_sculpt_v9".to_string();
    let missing_png = encode_rgba8_png_with_state(8, 8, &rgba, &missing_asset_state).unwrap();
    let fb = parse_png_heliodon_state_with_fallback(&missing_png, &[]).unwrap();
    assert_eq!(fb.asset.asset_id, "proc_sphere");

    // Foreign PNG without iTXt returns None.
    let plain_png = encode_rgba8_png(8, 8, &rgba).unwrap();
    assert!(parse_png_heliodon_state(&plain_png).is_none());

    // Corrupt iTXt CRC returns None safely.
    let mut bad_crc = card_png.clone();
    if let Some(pos) = bad_crc.windows(4).position(|w| w == b"iTXt") {
        let len = u32::from_be_bytes([
            bad_crc[pos - 4],
            bad_crc[pos - 3],
            bad_crc[pos - 2],
            bad_crc[pos - 1],
        ]) as usize;
        bad_crc[pos + 4 + len] ^= 0xFF;
    }
    assert!(parse_png_heliodon_state(&bad_crc).is_none());

    // Truncated / non-PNG bytes return None safely.
    assert!(parse_png_heliodon_state(&card_png[..12]).is_none());
    assert!(parse_png_heliodon_state(b"not a png").is_none());

    // Oversized (>256 KB) valid-CRC iTXt payload must return None safely.
    if let Some(iend_pos) = plain_png.windows(4).position(|w| w == b"IEND").map(|p| p - 4) {
        let big_payload = vec![b' '; MAX_PNG_ITXT_PAYLOAD_BYTES + 64];
        let mut chunk_data = Vec::new();
        chunk_data.extend_from_slice(HELIODON_PNG_ITXT_KEYWORD.as_bytes());
        chunk_data.extend_from_slice(&[0, 0, 0, 0, 0]);
        chunk_data.extend_from_slice(&big_payload);
        let mut crc_in = Vec::with_capacity(4 + chunk_data.len());
        crc_in.extend_from_slice(b"iTXt");
        crc_in.extend_from_slice(&chunk_data);
        let crc = crc32_ieee(&crc_in);
        let mut oversized_png = Vec::new();
        oversized_png.extend_from_slice(&plain_png[..iend_pos]);
        oversized_png.extend_from_slice(&(chunk_data.len() as u32).to_be_bytes());
        oversized_png.extend_from_slice(b"iTXt");
        oversized_png.extend_from_slice(&chunk_data);
        oversized_png.extend_from_slice(&crc.to_be_bytes());
        oversized_png.extend_from_slice(&plain_png[iend_pos..]);
        assert!(parse_png_heliodon_state(&oversized_png).is_none());
    }

    // Verify CRC32 helper consistency.
    assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
}

#[test]
fn test_form_vs_cast_shadow_on_oklab_and_notan() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();
    state.asset.ground_plane_enabled = true;
    state.lighting.hdri.intensity = 0.1;
    state.value_study.terminator_enabled = false;
    state.value_study.value_mode = ValueMode::Oklab;

    state.value_study.form_vs_cast_shadow_mode = false;
    let oklab_base = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    state.value_study.form_vs_cast_shadow_mode = true;
    let oklab_overlay = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    // Base OKLab pixels must remain monochrome grayscale; overlay must introduce cool form (B > R) and warm cast (R > B).
    let mut cool_form_px = 0_u32;
    let mut warm_cast_px = 0_u32;
    for y in 40..236_u32 {
        for x in 40..216_u32 {
            let base = pixel(&oklab_base, x, y);
            let ov = pixel(&oklab_overlay, x, y);
            let base_chroma = base[0].max(base[1]).max(base[2]) - base[0].min(base[1]).min(base[2]);
            assert!(base_chroma <= 2, "OKLab base pixel must be achromatic, got {:?}", base);
            if ov[2] as i32 - ov[0] as i32 > 18 {
                cool_form_px += 1;
            }
            if ov[0] as i32 - ov[2] as i32 > 18 {
                warm_cast_px += 1;
            }
        }
    }
    assert!(
        cool_form_px >= 150,
        "expected >=150 cool form-shadow pixels over OKLab, got {cool_form_px}"
    );
    assert!(
        warm_cast_px >= 80,
        "expected >=80 warm cast-shadow pixels over OKLab, got {warm_cast_px}"
    );

    // Notan 3T + Form vs Cast Shadow must also preserve readable colored shadow distinction.
    state.value_study.value_mode = ValueMode::Notan3t;
    let notan_overlay = engine.render_to_rgba8(&state, 256, 256, false).unwrap();
    let mut notan_cool = 0_u32;
    let mut notan_warm = 0_u32;
    for y in 40..236_u32 {
        for x in 40..216_u32 {
            let ov = pixel(&notan_overlay, x, y);
            if ov[2] as i32 - ov[0] as i32 > 18 {
                notan_cool += 1;
            }
            if ov[0] as i32 - ov[2] as i32 > 18 {
                notan_warm += 1;
            }
        }
    }
    assert!(
        notan_cool >= 150 && notan_warm >= 80,
        "expected cool ({notan_cool}) and warm ({notan_warm}) Form vs Cast overlay over Notan 3T"
    );
}

#[test]
fn test_v01x_preset_backward_compat() {
    let v01x_state_json = serde_json::json!({
        "schema_version": 1,
        "sync_meta": {
            "session_id": "11111111-1111-4111-8111-111111111111",
            "revision": 3,
            "updated_at_ms": 1700000000000_u64,
            "source_app": "desktop_pc",
            "live_sync_enabled": false
        },
        "ui": {
            "mode": "simple",
            "theme": "dark_studio",
            "calibrated_gray_backdrop": false,
            "calibrated_gray_frame": false
        },
        "asset": {
            "asset_id": "proc_sphere",
            "turntable_deg": { "yaw": 0.0, "pitch": 0.0, "roll": 0.0 },
            "rig_pose_deg": {
                "head": { "yaw": 0.0, "pitch": 0.0, "roll": 0.0 },
                "neck": { "yaw": 0.0, "pitch": 0.0, "roll": 0.0 },
                "eye_l": { "yaw": 0.0, "pitch": 0.0, "roll": 0.0 },
                "eye_r": { "yaw": 0.0, "pitch": 0.0, "roll": 0.0 },
                "shoulder_l": { "yaw": 0.0, "pitch": 0.0, "roll": 0.0 },
                "shoulder_r": { "yaw": 0.0, "pitch": 0.0, "roll": 0.0 }
            }
        },
        "camera": {
            "yaw_deg": 0.0, "pitch_deg": 0.0, "distance": 5.2, "target": [0.0, 0.0, 0.0],
            "projection": "perspective", "focal_length_mm": 85
        },
        "lighting": {
            "exposure_ev": 0.0,
            "active_preset_id": "classic_rembrandt",
            "hdri": { "source": "north_light", "custom_path": null, "rotation_deg": 0.0, "intensity": 0.35 },
            "lights": [{
                "id": "key_1", "kind": "key", "azimuth_deg": 45.0, "elevation_deg": 42.0,
                "distance": 2.5, "intensity": 2.8, "kelvin": 5200, "tint_rgb": [1.0, 1.0, 1.0],
                "area_size": [1.2, 1.2], "enabled": true, "muted": false, "solo": false, "casts_shadow": true
            }]
        },
        "material": {
            "preset": "matte_clay", "albedo_srgb": "#C4B9AD", "roughness": 0.88,
            "metallic": 0.0, "sss_weight": 0.0, "fresnel_rim_weight": 0.0
        },
        "value_study": {
            "tonemap": "agx", "value_mode": "off", "notan_threshold_bias": 0.0,
            "terminator_enabled": false, "terminator_color_hex": "#4F7DF8",
            "squint_enabled": false, "squint_amount": 0.65
        },
        "canvas_sample": {
            "active": false, "auto_apply": true, "key_hex": "#E6DFD5",
            "mid_hex": "#8A8279", "shadow_hex": "#2B2C33", "estimated_kelvin": 5500
        }
    })
    .to_string();

    let state = HeliodonState::from_json_str(&v01x_state_json).expect("v0.1.x state JSON loads");
    assert_eq!(state.lighting.gobo_mode, GoboMode::Off);
    assert!((state.lighting.gobo_scale - 1.0).abs() < 1e-5);
    assert!(!state.lighting.warm_key_cool_bounce_lock);
    assert_eq!(state.material.toon_steps, 3);
    assert!(!state.value_study.form_vs_cast_shadow_mode);

    let v01x_preset_json = serde_json::json!({
        "schema_version": 1,
        "id": "22222222-2222-4222-8222-222222222222",
        "name": "Legacy Studio",
        "category": "classic",
        "builtin": false,
        "created_at_ms": 1700000000000_u64,
        "updated_at_ms": 1700000000000_u64,
        "source_app": "desktop_pc",
        "asset_id": "proc_sphere",
        "lighting": serde_json::from_str::<serde_json::Value>(&v01x_state_json).unwrap()["lighting"],
        "material": serde_json::from_str::<serde_json::Value>(&v01x_state_json).unwrap()["material"]
    })
    .to_string();
    let preset: PresetFile = serde_json::from_str(&v01x_preset_json).expect("v0.1.x preset loads");
    preset.validate().unwrap();

    // Verify Warm Key <-> Cool Bounce lock + coalesced Undo/Redo gesture behavior.
    let mut ctrl = StateController::new(state);
    ctrl.state_mut().lighting.lights.push(LightEntry {
        id: "fill_1".to_string(),
        kind: LightKind::Fill,
        azimuth_deg: -60.0,
        elevation_deg: 10.0,
        distance: 2.5,
        intensity: 0.9,
        kelvin: 5500,
        color_mode: LightColorMode::Kelvin,
        tint_rgb: [1.0, 1.0, 1.0],
        area_size: [1.0, 1.0],
        enabled: true,
        muted: false,
        solo: false,
        casts_shadow: false,
    });
    ctrl.set_warm_key_cool_bounce_lock(true);
    ctrl.begin_gesture();
    ctrl.set_light_kelvin(0, 3800);
    ctrl.set_light_kelvin(0, 3200);
    ctrl.commit_gesture();

    let fill_k = ctrl.state().lighting.lights[1].kelvin;
    assert!(
        (6800..=7500).contains(&fill_k),
        "3200K warm key must drive cool bounce fill into 6800..=7500K, got {fill_k}"
    );
    assert!(ctrl.state().lighting.hemisphere.enabled);
    assert!(ctrl.undo());
    assert_eq!(ctrl.state().lighting.lights[0].kelvin, 5200);
    assert!(ctrl.redo());
    assert_eq!(ctrl.state().lighting.lights[0].kelvin, 3200);
}

#[test]
fn test_contact_sheet_3slot_dimensions_and_alpha() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();
    state.asset.asset_id = "proc_planar_head".to_string();
    state.camera.slots = [None, None, None];

    let png_bytes = engine
        .render_contact_sheet_3slot_png(&state, None, 128, 128, true)
        .expect("3-slot contact sheet PNG");
    let parsed_state = parse_png_heliodon_state(&png_bytes).expect("contact sheet must embed iTXt");
    assert_eq!(parsed_state.asset.asset_id, "proc_planar_head");

    let decoder = png::Decoder::new(Cursor::new(&png_bytes));
    let mut reader = decoder.read_info().unwrap();
    let mut rgba = vec![0_u8; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgba).unwrap();
    assert_eq!(info.width, 384);
    assert_eq!(info.height, 128);
    rgba.truncate(info.buffer_size());

    let sheet_frame = RenderedFrame {
        width: info.width,
        height: info.height,
        tier_level: 1,
        rgba8: rgba,
    };

    // All 3 tiles must preserve transparent corners (alpha=0) and opaque subject centers (alpha=255).
    for tile in 0..3_u32 {
        let x0 = tile * 128;
        assert_eq!(pixel(&sheet_frame, x0 + 4, 4)[3], 0);
        assert_eq!(pixel(&sheet_frame, x0 + 64, 64)[3], 255);
    }

    // Fallback Front / 3/4 / Side angles must produce distinct tile images.
    let tile_diff = |t_a: u32, t_b: u32| -> f64 {
        let mut sum = 0.0;
        for y in 24..104_u32 {
            for x in 24..104_u32 {
                let pa = pixel(&sheet_frame, t_a * 128 + x, y);
                let pb = pixel(&sheet_frame, t_b * 128 + x, y);
                sum += (luma_u8(pa) - luma_u8(pb)).abs();
            }
        }
        sum / (80.0 * 80.0)
    };
    assert!(tile_diff(0, 1) > 2.0, "Front and 3/4 tiles must differ");
    assert!(tile_diff(1, 2) > 2.0, "3/4 and Side tiles must differ");

    // Saved slot 0 overrides Front fallback.
    state.camera.slots[0] = Some(CameraSlot {
        yaw_deg: -90.0,
        pitch_deg: 20.0,
        distance: 5.2,
        target: [0.0, 0.0, 0.0],
        projection: ProjectionMode::Perspective,
        focal_length_mm: 85,
    });
    let overridden = engine
        .render_contact_sheet_3slot_rgba8(&state, None, 128, 128, true)
        .unwrap();
    let mut tile0_diff = 0.0;
    for y in 24..104_u32 {
        for x in 24..104_u32 {
            tile0_diff += (luma_u8(pixel(&sheet_frame, x, y)) - luma_u8(pixel(&overridden, x, y))).abs();
        }
    }
    assert!(tile0_diff / (80.0 * 80.0) > 2.0, "Saved camera slot 0 must override fallback");
}
