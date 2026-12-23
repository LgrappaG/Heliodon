//! Wave 1B (`v0.2.0-b`) Turn 1 mandatory core verification tests.

use formcore::gizmo_controller::camera_basis;
use formcore::state::{
    spherical_to_dir, viewport_3d_rect, GoboMode, MaterialPreset, PerspectiveGridMode,
    ProjectionMode, RefViewMode, ValueMode,
};
use formcore::storage::PresetFile;
use formcore::{
    analyze_ref_photo_lighting_and_value, compute_horizon_ndc_y, estimate_key_direction_from_pins,
    landmarks_for_asset, FormCoreEngine, HeadlessConfig, HeliodonState, RenderedFrame,
};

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

fn assert_all_finite_rgba(frame: &RenderedFrame) {
    assert_eq!(frame.rgba8.len(), (frame.width * frame.height * 4) as usize);
}

fn diff_pixel_positions(a: &RenderedFrame, b: &RenderedFrame, threshold: i32) -> Vec<(u32, u32)> {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let mut pts = Vec::new();
    for y in 0..a.height {
        for x in 0..a.width {
            let pa = pixel(a, x, y);
            let pb = pixel(b, x, y);
            let d = (pa[0] as i32 - pb[0] as i32)
                .abs()
                .max((pa[1] as i32 - pb[1] as i32).abs())
                .max((pa[2] as i32 - pb[2] as i32).abs());
            if d > threshold {
                pts.push((x, y));
            }
        }
    }
    pts
}

#[test]
fn test_loomis_flip_h_turntable_and_lens_parity() {
    // 1. Manifest landmarks for model1..model5 & non-head suppression
    for id in ["model1", "model2", "model3", "model4", "model5"] {
        let lm = landmarks_for_asset(id).unwrap_or_else(|| panic!("missing landmarks for {id}"));
        assert!(lm.sphere_radius_ratio > 0.1 && lm.sphere_radius_ratio <= 0.5);
        assert!(lm.cranium_center_xyz[1] > 0.0, "{id} cranium center y > 0");
    }
    for non_head in [
        "hand_right",
        "proc_box",
        "proc_cylinder",
        "proc_cone",
        "proc_torus",
        "proc_cluster",
    ] {
        assert!(
            landmarks_for_asset(non_head).is_none(),
            "{non_head} must suppress Loomis landmarks"
        );
    }
    assert!(landmarks_for_asset("proc_sphere").is_some());
    assert!(landmarks_for_asset("asaro_head").is_some());

    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");

    // 2. Non-head primitive (proc_box) must draw ZERO Loomis guide pixels
    let mut box_state = HeliodonState::default();
    box_state.asset.asset_id = "proc_box".to_string();
    box_state.guides.loomis_guides_enabled = false;
    let box_off = engine.render_to_rgba8(&box_state, 192, 192, false).unwrap();
    box_state.guides.loomis_guides_enabled = true;
    let box_on = engine.render_to_rgba8(&box_state, 192, 192, false).unwrap();
    assert!(
        diff_pixel_positions(&box_off, &box_on, 1).is_empty(),
        "proc_box must not draw Loomis guides"
    );

    // 3. proc_sphere + MatCap + gizmos_visible=false must still render Loomis guides cleanly
    let mut state = HeliodonState::default();
    state.asset.asset_id = "proc_sphere".to_string();
    state.material.preset = MaterialPreset::MatCap;
    state.ui.gizmos_visible = false;
    state.guides.loomis_guides_enabled = false;
    let off = engine.render_to_rgba8(&state, 224, 224, false).unwrap();
    state.guides.loomis_guides_enabled = true;
    let on = engine.render_to_rgba8(&state, 224, 224, false).unwrap();
    let loomis_pts = diff_pixel_positions(&off, &on, 10);
    assert!(
        loomis_pts.len() >= 120,
        "Loomis guides must render even on MatCap + gizmos_visible=false (got {} px)",
        loomis_pts.len()
    );

    // 4. Focal lengths (24mm, 50mm, 135mm) and Ortho all render cleanly
    for (proj, mm) in [
        (ProjectionMode::Perspective, 24_u32),
        (ProjectionMode::Perspective, 50_u32),
        (ProjectionMode::Perspective, 135_u32),
        (ProjectionMode::Ortho, 85_u32),
    ] {
        state.camera.projection = proj;
        state.camera.focal_length_mm = mm;
        state.guides.loomis_guides_enabled = false;
        let base = engine.render_to_rgba8(&state, 192, 192, false).unwrap();
        state.guides.loomis_guides_enabled = true;
        let with_l = engine.render_to_rgba8(&state, 192, 192, false).unwrap();
        assert_all_finite_rgba(&with_l);
        assert!(
            diff_pixel_positions(&base, &with_l, 8).len() >= 80,
            "Loomis missing for proj={proj:?} lens={mm}mm"
        );
    }

    // 5. Turntable yaw rotation & Flip H parity on an asymmetric head/turntable pose
    state.camera.projection = ProjectionMode::Perspective;
    state.camera.focal_length_mm = 85;
    state.material.preset = MaterialPreset::MatteClay;
    state.material.albedo_srgb = "#7A746D".to_string();
    state.asset.turntable_deg.yaw = 32.0;
    state.guides.loomis_guides_enabled = false;
    let tt_base = engine.render_to_rgba8(&state, 224, 224, false).unwrap();
    state.guides.loomis_guides_enabled = true;
    let tt_norm = engine.render_to_rgba8(&state, 224, 224, false).unwrap();

    state.camera.flip_h = true;
    state.guides.loomis_guides_enabled = false;
    let flip_base = engine.render_to_rgba8(&state, 224, 224, false).unwrap();
    state.guides.loomis_guides_enabled = true;
    let tt_flip = engine.render_to_rgba8(&state, 224, 224, false).unwrap();

    // Every changed Loomis pixel in normal view should correspond to a mirrored pixel under Flip H.
    let norm_pts = diff_pixel_positions(&tt_base, &tt_norm, 6);
    let flip_pts = diff_pixel_positions(&flip_base, &tt_flip, 6);
    assert!(
        norm_pts.len() >= 100 && flip_pts.len() >= 100,
        "expected >=100 Loomis pixels (norm={}, flip={})",
        norm_pts.len(),
        flip_pts.len()
    );
    let mean_x_norm: f64 = norm_pts.iter().map(|p| p.0 as f64).sum::<f64>() / norm_pts.len() as f64;
    let mean_x_flip: f64 = flip_pts.iter().map(|p| p.0 as f64).sum::<f64>() / flip_pts.len() as f64;
    assert!(
        ((mean_x_norm + mean_x_flip) - 223.0).abs() < 4.0,
        "Flip H Loomis centroid not mirrored around x=111.5: norm={mean_x_norm:.1}, flip={mean_x_flip:.1}"
    );
}

#[test]
fn test_loomis_custom_offset_and_scale() {
    // Validation clamp bounds
    let mut st = HeliodonState::default();
    st.guides.loomis_offset_y = -0.5;
    st.guides.loomis_scale = 0.5;
    st.validate().unwrap();
    st.guides.loomis_offset_y = 0.5;
    st.guides.loomis_scale = 1.6;
    st.validate().unwrap();
    st.guides.loomis_offset_y = 0.75;
    assert!(st.validate().is_err());
    st.guides.loomis_offset_y = 0.0;
    st.guides.loomis_scale = 2.0;
    assert!(st.validate().is_err());

    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut base_st = HeliodonState::default();
    base_st.asset.asset_id = "proc_sphere".to_string();
    base_st.guides.loomis_guides_enabled = false;
    let bg = engine.render_to_rgba8(&base_st, 224, 224, false).unwrap();

    // Vertical offset_y shifts Loomis pixels upward (-Y in screen coords)
    let mut low_st = base_st.clone();
    low_st.guides.loomis_guides_enabled = true;
    low_st.guides.loomis_offset_y = -0.25;
    let low = engine.render_to_rgba8(&low_st, 224, 224, false).unwrap();

    let mut high_st = base_st.clone();
    high_st.guides.loomis_guides_enabled = true;
    high_st.guides.loomis_offset_y = 0.25;
    let high = engine.render_to_rgba8(&high_st, 224, 224, false).unwrap();

    let low_pts = diff_pixel_positions(&bg, &low, 10);
    let high_pts = diff_pixel_positions(&bg, &high, 10);
    let low_y: f64 = low_pts.iter().map(|p| p.1 as f64).sum::<f64>() / low_pts.len() as f64;
    let high_y: f64 = high_pts.iter().map(|p| p.1 as f64).sum::<f64>() / high_pts.len() as f64;
    assert!(
        high_y < low_y - 12.0,
        "positive loomis_offset_y must shift guides higher on screen: high_y={high_y:.1}, low_y={low_y:.1}"
    );

    // Scale expands vertical pixel span
    let mut small_st = base_st.clone();
    small_st.guides.loomis_guides_enabled = true;
    small_st.guides.loomis_scale = 0.65;
    let small = engine.render_to_rgba8(&small_st, 224, 224, false).unwrap();

    let mut large_st = base_st;
    large_st.guides.loomis_guides_enabled = true;
    large_st.guides.loomis_scale = 1.45;
    let large = engine.render_to_rgba8(&large_st, 224, 224, false).unwrap();

    let span_y = |pts: &[(u32, u32)]| -> u32 {
        let min_y = pts.iter().map(|p| p.1).min().unwrap_or(0);
        let max_y = pts.iter().map(|p| p.1).max().unwrap_or(0);
        max_y.saturating_sub(min_y)
    };
    let s_span = span_y(&diff_pixel_positions(&bg, &small, 10));
    let l_span = span_y(&diff_pixel_positions(&bg, &large, 10));
    assert!(
        l_span > s_span + 20,
        "larger loomis_scale must expand vertical span: small={s_span}, large={l_span}"
    );
}

#[test]
fn test_perspective_grid_horizon_math() {
    let mut cam = HeliodonState::default().camera;
    cam.projection = ProjectionMode::Perspective;
    cam.focal_length_mm = 50;

    cam.pitch_deg = 0.0;
    let h0 = compute_horizon_ndc_y(&cam);
    assert!(h0.abs() < 1e-6);

    cam.pitch_deg = 30.0;
    let hp30 = compute_horizon_ndc_y(&cam);
    assert!(hp30.is_finite() && hp30 > 1.0);

    cam.pitch_deg = -30.0;
    let hm30 = compute_horizon_ndc_y(&cam);
    assert!(hm30.is_finite() && (hp30 + hm30).abs() < 1e-5);

    cam.projection = ProjectionMode::Ortho;
    cam.pitch_deg = 30.0;
    assert_eq!(compute_horizon_ndc_y(&cam), 0.0);

    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut st = HeliodonState::default();
    st.asset.asset_id = "proc_box".to_string();
    st.guides.grid_opacity = 0.45;
    st.camera.focal_length_mm = 24;

    // 24mm half-FOV is ~26.6 deg, so 0 and +/-15 deg keep the physical horizon inside the viewport,
    // and Ortho keeps horizon at center; +30 deg tests steep ground perspective grid.
    for &(proj, pitch, expect_horizon_in_frame) in &[
        (ProjectionMode::Perspective, 0.0_f32, true),
        (ProjectionMode::Perspective, 15.0_f32, true),
        (ProjectionMode::Perspective, -15.0_f32, true),
        (ProjectionMode::Perspective, 30.0_f32, false),
        (ProjectionMode::Ortho, 20.0_f32, true),
    ] {
        st.camera.projection = proj;
        st.camera.pitch_deg = pitch;

        st.guides.perspective_grid_mode = PerspectiveGridMode::Off;
        let base = engine.render_to_rgba8(&st, 224, 224, false).unwrap();

        st.guides.perspective_grid_mode = PerspectiveGridMode::Horizon;
        let hor = engine.render_to_rgba8(&st, 224, 224, false).unwrap();
        let hor_pts = diff_pixel_positions(&base, &hor, 8);
        if expect_horizon_in_frame {
            assert!(
                hor_pts.len() >= 40,
                "Horizon line missing for {proj:?} pitch={pitch}"
            );
        }

        st.guides.perspective_grid_mode = PerspectiveGridMode::Grid1p;
        let g1 = engine.render_to_rgba8(&st, 224, 224, false).unwrap();
        st.guides.perspective_grid_mode = PerspectiveGridMode::Grid2p;
        let g2 = engine.render_to_rgba8(&st, 224, 224, false).unwrap();

        if pitch >= 0.0 {
            assert!(diff_pixel_positions(&hor, &g1, 8).len() >= 40);
            assert!(
                diff_pixel_positions(&g1, &g2, 8).len() >= 40,
                "Grid1p and Grid2p must differ visually for {proj:?} pitch={pitch}"
            );
        }
    }
}

#[test]
fn test_diptych_ref_notan_squint_and_flip_h_parity() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");

    // 1. Flat #808080 reference photo must bypass HDR tonemapper in Diptych (staying [127..129])
    let gray_ref = vec![128_u8; 64 * 64 * 4];
    let mut flat_gray = Vec::with_capacity(64 * 64 * 4);
    for px in gray_ref.chunks_exact(4) {
        flat_gray.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    engine.load_ref_photo_rgba8(64, 64, &flat_gray).unwrap();

    let mut st = HeliodonState::default();
    st.apply_classic_preset("classic_rembrandt").unwrap();
    st.ui.calibrated_gray_backdrop = true;
    st.reference.view_mode = RefViewMode::Diptych;
    st.reference.split_pos = 0.5;
    st.reference.filter_enabled = false;
    st.value_study.value_mode = ValueMode::Off;

    let diptych_flat = engine.render_to_rgba8(&st, 256, 256, false).unwrap();
    let left_mid = pixel(&diptych_flat, 64, 128);
    assert!(
        (left_mid[0] as i32 - 128).abs() <= 1
            && (left_mid[1] as i32 - 128).abs() <= 1
            && (left_mid[2] as i32 - 128).abs() <= 1,
        "Diptych ref photo must bypass tonemap and stay #808080 +/-1 LSB, got {left_mid:?}"
    );
    // Calibrated gray backdrop corner in right half stays #808080
    let right_corner = pixel(&diptych_flat, 248, 8);
    assert!(
        (right_corner[0] as i32 - 128).abs() <= 1,
        "calibrated gray backdrop must stay [127..129], got {right_corner:?}"
    );

    // 2. Colorful 3-band reference photo (dark blue, mid orange, bright cream) for OKLab / Notan 3T + bias
    let mut bands = Vec::with_capacity(96 * 96 * 4);
    for y in 0..96_u32 {
        for _x in 0..96_u32 {
            let rgb = if y < 32 {
                [245_u8, 232, 200] // bright high band
            } else if y < 64 {
                [220, 125, 45] // saturated mid band
            } else {
                [28, 42, 95] // dark cool band
            };
            bands.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    engine.load_ref_photo_rgba8(96, 96, &bands).unwrap();
    st.reference.filter_enabled = true;
    st.value_study.value_mode = ValueMode::Oklab;
    let oklab_f = engine.render_to_rgba8(&st, 256, 256, false).unwrap();
    let mid_px = pixel(&oklab_f, 64, 128);
    let chroma = mid_px[0].max(mid_px[1]).max(mid_px[2]) - mid_px[0].min(mid_px[1]).min(mid_px[2]);
    assert!(
        chroma <= 2,
        "Filter Ref Too + OKLab must turn saturated ref achromatic, got {mid_px:?}"
    );

    // Notan 3T + threshold bias parity on left ref vs right 3D
    // Note: 96x96 (aspect 1.0) inside 128x256 left panel (aspect 0.5) occupies y in [64..192]:
    // top band=[64..106], mid band=[107..149], bottom band=[150..192].
    st.value_study.value_mode = ValueMode::Notan3t;
    st.value_study.notan_threshold_bias = 0.0;
    let notan_zero = engine.render_to_rgba8(&st, 256, 256, false).unwrap();
    let top_band = pixel(&notan_zero, 64, 80);
    let bot_band = pixel(&notan_zero, 64, 176);
    assert!((top_band[0] as i32 - 224).abs() <= 4, "bright Notan band expected ~224, got {top_band:?}");
    assert!((bot_band[0] as i32 - 36).abs() <= 4, "dark Notan band expected ~36, got {bot_band:?}");

    st.value_study.notan_threshold_bias = -0.35;
    let notan_neg = engine.render_to_rgba8(&st, 256, 256, false).unwrap();
    let mid_neg = pixel(&notan_neg, 64, 128);
    st.value_study.notan_threshold_bias = 0.35;
    let notan_pos = engine.render_to_rgba8(&st, 256, 256, false).unwrap();
    let mid_pos = pixel(&notan_pos, 64, 128);
    assert!(
        mid_pos[0] > mid_neg[0] + 40,
        "notan_threshold_bias must shift left ref Notan stops identically to 3D: neg={mid_neg:?}, pos={mid_pos:?}"
    );

    // 3. 13-Tap Squint edge clamp check: bright white left ref next to unlit dark right 3D scene must NOT bleed across split
    let white_ref = vec![255_u8; 64 * 64 * 4];
    engine.load_ref_photo_rgba8(64, 64, &white_ref).unwrap();
    let mut bleed_st = HeliodonState::default();
    bleed_st.ui.calibrated_gray_backdrop = false; // Dark Studio (#1D1F24)
    bleed_st.lighting.lights[0].muted = true;
    bleed_st.lighting.hdri.intensity = 0.0;
    bleed_st.reference.view_mode = RefViewMode::Diptych;
    bleed_st.reference.split_pos = 0.5;
    bleed_st.reference.filter_enabled = true;
    bleed_st.value_study.squint_enabled = true;
    bleed_st.value_study.squint_amount = 1.0;

    let squint_bleed = engine.render_to_rgba8(&bleed_st, 256, 256, false).unwrap();
    // 2px right of divider (split_px=128 -> x=130) must stay dark studio (~29..36), zero white bleed!
    let right_edge_px = pixel(&squint_bleed, 130, 128);
    assert!(
        right_edge_px[0] < 45,
        "13-tap Squint bled white left ref across Diptych divider into right 3D half: {right_edge_px:?}"
    );

    // 4. Flip H in Diptych: 3D bust stays inside right half and mirrors horizontally within [128..256]
    let mut flip_st = HeliodonState::default();
    flip_st.apply_classic_preset("classic_rembrandt").unwrap();
    flip_st.reference.view_mode = RefViewMode::Diptych;
    flip_st.reference.split_pos = 0.5;
    flip_st.camera.flip_h = false;
    let d_norm = engine.render_to_rgba8(&flip_st, 256, 256, false).unwrap();
    flip_st.camera.flip_h = true;
    let d_flip = engine.render_to_rgba8(&flip_st, 256, 256, false).unwrap();

    // Left half remains white reference photo even under Flip H (3D never leaks into left half!)
    assert!(luma_u8(pixel(&d_flip, 64, 128)) > 235.0);
    // Right half (split=0.5 => vp_3d = [128..256], center=192): lit side swaps around x=192
    let norm_right_l = luma_u8(pixel(&d_norm, 206, 114));
    let flip_left_l = luma_u8(pixel(&d_flip, 178, 114));
    assert!(
        (norm_right_l - flip_left_l).abs() < 12.0,
        "Diptych Flip H must mirror 3D inside right half: norm_r={norm_right_l:.1}, flip_l={flip_left_l:.1}"
    );
    let vp_check = viewport_3d_rect(256, 256, RefViewMode::Diptych, 0.5);
    assert_eq!((vp_check.x, vp_check.w), (128, 128));
}

#[test]
fn test_ref_underlay_overlay_clear_and_export_clean() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    // Bright cyan reference photo so any bleed into export/clear is unmistakable
    let mut cyan = Vec::with_capacity(64 * 64 * 4);
    for _ in 0..(64 * 64) {
        cyan.extend_from_slice(&[20, 220, 240, 255]);
    }
    engine.load_ref_photo_rgba8(64, 64, &cyan).unwrap();
    assert!(engine.has_ref_photo());

    let mut st = HeliodonState::default();
    st.apply_classic_preset("classic_rembrandt").unwrap();
    st.guides.loomis_guides_enabled = true;
    st.guides.perspective_grid_mode = PerspectiveGridMode::Grid2p;

    st.reference.view_mode = RefViewMode::Off;
    let off = engine.render_to_rgba8(&st, 192, 192, false).unwrap();

    st.reference.view_mode = RefViewMode::Underlay;
    st.reference.opacity = 0.85;
    let underlay = engine.render_to_rgba8(&st, 192, 192, false).unwrap();
    // Exterior backdrop pixel should show cyan underlay while center sphere stays lit gray/clay
    assert!((pixel(&underlay, 16, 16)[2] as i32) > (pixel(&off, 16, 16)[2] as i32) + 80);

    st.reference.view_mode = RefViewMode::Overlay;
    st.reference.opacity = 0.65;
    let overlay = engine.render_to_rgba8(&st, 192, 192, false).unwrap();
    // Center sphere itself gets tinted cyan in Overlay (Red drops sharply)
    assert!(
        (pixel(&underlay, 84, 84)[0] as i32) > (pixel(&overlay, 84, 84)[0] as i32) + 50,
        "cyan Overlay must tint center sphere: underlay={:?}, overlay={:?}",
        pixel(&underlay, 84, 84),
        pixel(&overlay, 84, 84)
    );

    // Clear ref photo must refresh post_bg immediately (no stale cyan texture)
    engine.clear_ref_photo();
    assert!(!engine.has_ref_photo());
    st.reference.view_mode = RefViewMode::Underlay;
    let cleared = engine.render_to_rgba8(&st, 192, 192, false).unwrap();
    assert!(
        diff_pixel_positions(&off, &cleared, 1).is_empty(),
        "clear_ref_photo must refresh post_bg cleanly with zero stale ref pixels"
    );

    // Re-upload cyan ref photo and verify transparent_bg export & 3-Slot Contact Sheet stay 100% clean
    engine.load_ref_photo_rgba8(64, 64, &cyan).unwrap();
    st.reference.view_mode = RefViewMode::Diptych;
    st.reference.split_pos = 0.5;
    st.guides.loomis_guides_enabled = true;
    st.guides.perspective_grid_mode = PerspectiveGridMode::Grid2p;

    let snap = engine.render_to_rgba8(&st, 192, 192, true).unwrap();
    assert_eq!(
        pixel(&snap, 8, 8),
        [0, 0, 0, 0],
        "transparent_bg export must suppress Ref Photo and 3D Guides"
    );
    assert_eq!(
        pixel(&snap, 96, 96)[3],
        255,
        "transparent_bg export must center full 3D sphere (not half-split Diptych)"
    );

    let sheet_opaque = engine
        .render_contact_sheet_3slot_rgba8(&st, None, 96, 96, false)
        .unwrap();
    // Contact sheet uses snapshot_targets => Ref Photo & Guides must be suppressed on all 3 tiles
    for tile in 0..3_u32 {
        let corner = pixel(&sheet_opaque, tile * 96 + 4, 4);
        assert!(
            corner[2] < 45,
            "contact sheet tile {tile} leaked cyan reference photo: {corner:?}"
        );
    }
}

#[test]
fn test_sampler_highlight_shadow_angle_and_front_rim() {
    // 1. Distance-based hemisphere projection (no z=0 degeneracy!) & Front/Rim inversion
    let front = estimate_key_direction_from_pins([0.65, 0.35], [0.35, 0.65], 0.0, 0.0, false, false);
    assert!(!front.used_fallback);
    assert!(
        front.cam_space_dir[2] > 0.35,
        "Front pin estimate must have nz > 0.35 (no z=0 bug), got {:?}",
        front.cam_space_dir
    );

    let rim = estimate_key_direction_from_pins([0.65, 0.35], [0.35, 0.65], 0.0, 0.0, false, true);
    assert!(
        rim.cam_space_dir[2] < -0.35,
        "Rim pin estimate must invert nz < -0.35, got {:?}",
        rim.cam_space_dir
    );
    let (_, _, cam_dir0) = camera_basis(0.0, 0.0);
    let front_w = spherical_to_dir(front.azimuth_deg, front.elevation_deg);
    let rim_w = spherical_to_dir(rim.azimuth_deg, rim.elevation_deg);
    assert!(front_w.dot(cam_dir0) > 0.35);
    assert!(rim_w.dot(cam_dir0) < -0.35);

    // 2. Camera yaw rotation rotates estimated world direction accordingly
    let rot90 = estimate_key_direction_from_pins([0.65, 0.35], [0.35, 0.65], 90.0, 0.0, false, false);
    let (_, _, cam_dir90) = camera_basis(90.0, 0.0);
    let rot90_w = spherical_to_dir(rot90.azimuth_deg, rot90.elevation_deg);
    assert!(rot90_w.dot(cam_dir90) > 0.35);
    assert!((front_w.dot(rot90_w)).abs() < 0.85, "camera yaw must rotate world key angle");

    // 3. Coincident pins fall back safely without NaN
    let coinc = estimate_key_direction_from_pins([0.5, 0.5], [0.5, 0.5], 15.0, 10.0, false, false);
    assert!(coinc.used_fallback);
    assert!(coinc.azimuth_deg.is_finite() && coinc.elevation_deg.is_finite());
    assert!(coinc.cam_space_dir[2] > 0.35);

    // 4. Blank white paper fallback + signed notan_threshold_bias
    let blank_white = vec![255_u8; 32 * 32 * 4];
    let white_res = analyze_ref_photo_lighting_and_value(&blank_white, 32, 32).unwrap();
    assert!(white_res.confidence < 0.2, "blank white confidence={}", white_res.confidence);
    assert_eq!(white_res.notan_threshold_bias, 0.0);
    assert_eq!(white_res.key_kelvin, 5500);

    // Bright high-key image -> negative notan_threshold_bias
    let mut high_key = Vec::with_capacity(64 * 64 * 4);
    for i in 0..(64 * 64) {
        let rgb = if i % 4 == 0 { [248, 225, 195] } else { [205, 185, 165] };
        high_key.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    let hk_res = analyze_ref_photo_lighting_and_value(&high_key, 64, 64).unwrap();
    assert!(
        hk_res.notan_threshold_bias < 0.0,
        "high-key bright image must produce negative notan_threshold_bias, got {}",
        hk_res.notan_threshold_bias
    );

    // Dark low-key image -> positive notan_threshold_bias
    let mut low_key = Vec::with_capacity(64 * 64 * 4);
    for i in 0..(64 * 64) {
        let rgb = if i % 4 == 0 { [85, 72, 68] } else { [36, 40, 52] };
        low_key.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    let lk_res = analyze_ref_photo_lighting_and_value(&low_key, 64, 64).unwrap();
    assert!(
        lk_res.notan_threshold_bias > 0.0,
        "low-key dark image must produce positive notan_threshold_bias, got {}",
        lk_res.notan_threshold_bias
    );
}

#[test]
fn test_v01x_and_v020a_preset_backward_compat() {
    let v01x_json = serde_json::json!({
        "schema_version": 1,
        "sync_meta": {
            "session_id": "11111111-1111-4111-8111-111111111111",
            "revision": 1,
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

    let s1 = HeliodonState::from_json_str(&v01x_json).expect("v0.1.x state deserializes");
    assert!(!s1.guides.loomis_guides_enabled);
    assert_eq!(s1.guides.perspective_grid_mode, PerspectiveGridMode::Off);
    assert_eq!(s1.reference.view_mode, RefViewMode::Off);
    assert!((s1.reference.split_pos - 0.5).abs() < 1e-6);

    // v0.2.0-a JSON (with gobo_mode, toon_steps, form_vs_cast_shadow_mode, without guides/reference)
    let mut v020a_val: serde_json::Value = serde_json::from_str(&v01x_json).unwrap();
    v020a_val["lighting"]["gobo_mode"] = serde_json::json!("window");
    v020a_val["material"]["preset"] = serde_json::json!("toon");
    v020a_val["material"]["toon_steps"] = serde_json::json!(4);
    v020a_val["value_study"]["form_vs_cast_shadow_mode"] = serde_json::json!(true);
    let s2 = HeliodonState::from_json_str(&v020a_val.to_string()).expect("v0.2.0-a state deserializes");
    assert_eq!(s2.lighting.gobo_mode, GoboMode::Window);
    assert_eq!(s2.material.preset, MaterialPreset::Toon);
    assert!(s2.value_study.form_vs_cast_shadow_mode);
    assert_eq!(s2.reference.view_mode, RefViewMode::Off);

    // PresetFile serialization must NEVER store reference photo state
    let preset = PresetFile::from_state(
        "Wave 1B Test Preset",
        formcore::storage::PresetCategory::Custom,
        formcore::storage::PresetSourceApp::DesktopPc,
        &s2,
    )
    .unwrap();
    let preset_json = serde_json::to_value(&preset).unwrap();
    assert!(preset_json.get("reference").is_none());
}
