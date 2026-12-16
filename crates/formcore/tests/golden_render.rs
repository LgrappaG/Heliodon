//! Dual-layer headless GPU verification:
//! 1. Hard analytical pixel invariants (Rembrandt contrast, Notan 3T buckets, Terminator Cobalt shift,
//!    Squint gradient drop, #808080 calibration, Planar Head Skin SSS warmth, alpha, 347x513 stride, Tier 2).
//! 2. Committed baseline PNG comparison (`tests/golden/<name>.png`, RMSE <= 1.5, `UPDATE_GOLDENS=1`).

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

use formcore::state::{MaterialPreset, Theme, TonemapMode, ValueMode};
use formcore::{FormCoreEngine, HeadlessConfig, HeliodonState, RenderedFrame};

fn golden_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join(name)
}

fn save_png(path: &Path, frame: &RenderedFrame) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create golden dir");
    }
    let file = File::create(path).expect("create golden png");
    let w = BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, frame.width, frame.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("write png header");
    writer.write_image_data(&frame.rgba8).expect("write png data");
}

fn load_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let file = File::open(path).unwrap_or_else(|e| {
        panic!("missing golden PNG {} ({e}); run with UPDATE_GOLDENS=1 first", path.display())
    });
    let decoder = png::Decoder::new(BufReader::new(file));
    let mut reader = decoder.read_info().expect("read png info");
    let mut buf = vec![0; reader.output_buffer_size().expect("png output buffer size")];
    let info = reader.next_frame(&mut buf).expect("decode png frame");
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

fn verify_or_update_golden(name: &str, frame: &RenderedFrame) {
    let path = golden_path(name);
    if std::env::var("UPDATE_GOLDENS").as_deref() == Ok("1") {
        save_png(&path, frame);
        return;
    }

    let (gw, gh, expected) = load_png(&path);
    assert_eq!(frame.width, gw, "{name} width mismatch");
    assert_eq!(frame.height, gh, "{name} height mismatch");
    assert_eq!(frame.rgba8.len(), expected.len(), "{name} byte length mismatch");

    let mut sq_err = 0.0_f64;
    for (a, b) in frame.rgba8.iter().zip(expected.iter()) {
        let d = (*a as f64) - (*b as f64);
        sq_err += d * d;
    }
    let rmse = (sq_err / frame.rgba8.len() as f64).sqrt();
    assert!(
        rmse <= 1.5,
        "{name} golden RMSE {rmse:.3} exceeded 1.5 threshold"
    );
}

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

fn rect_mean_luma(frame: &RenderedFrame, x0: u32, y0: u32, x1: u32, y1: u32) -> f64 {
    let mut sum = 0.0_f64;
    let mut count = 0.0_f64;
    for y in y0..y1 {
        for x in x0..x1 {
            sum += luma_u8(pixel(frame, x, y));
            count += 1.0;
        }
    }
    sum / count.max(1.0)
}

#[test]
fn golden_rembrandt_sphere() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();

    let frame = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    // Exterior corner must match Dark Studio #1D1F24 = (29, 31, 36) within +/-1 LSB
    let corner = pixel(&frame, 8, 8);
    assert!(
        (corner[0] as i32 - 29).abs() <= 1
            && (corner[1] as i32 - 31).abs() <= 1
            && (corner[2] as i32 - 36).abs() <= 1
            && corner[3] == 255,
        "unexpected Dark Studio backdrop corner: {corner:?}"
    );

    // Upper-right illuminated quadrant vs lower-left shadow quadrant
    let upper_right = rect_mean_luma(&frame, 134, 82, 168, 118);
    let lower_left = rect_mean_luma(&frame, 88, 138, 122, 174);
    assert!(
        upper_right > lower_left + 35.0,
        "Rembrandt lighting should illuminate upper-right ({upper_right:.1}) >> lower-left ({lower_left:.1})"
    );

    verify_or_update_golden("rembrandt_sphere.png", &frame);
}

#[test]
fn golden_notan_3t_sphere() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();
    state.value_study.value_mode = ValueMode::Notan3t;

    let frame = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    // Sample strictly inside the sphere (r <= 74px around center 128,128) to avoid silhouette AA edge.
    // Anti-aliased Notan transitions produce a narrow 1px blend between stop bands, so >=88% of interior
    // pixels must concentrate in <=3 primary stop buckets (with >=2 distinct stops active).
    let mut bucket_counts = std::collections::BTreeMap::<u8, usize>::new();
    let mut total = 0_usize;
    for y in 54..202 {
        for x in 54..202 {
            let dx = x as f32 - 128.0;
            let dy = y as f32 - 128.0;
            if dx * dx + dy * dy <= 74.0 * 74.0 {
                let px = pixel(&frame, x, y);
                *bucket_counts.entry(px[0] / 8).or_insert(0) += 1;
                total += 1;
            }
        }
    }
    let mut counts: Vec<usize> = bucket_counts.into_values().collect();
    counts.sort_unstable_by(|a, b| b.cmp(a));
    let top3: usize = counts.iter().take(3).sum();
    assert!(
        counts.len() >= 2 && counts[1] * 20 >= total && top3 * 100 >= total * 88,
        "Notan 3T interior should concentrate into 2..=3 primary stops (>=88%), got {counts:?} out of {total}"
    );

    verify_or_update_golden("notan_3t_sphere.png", &frame);
}

#[test]
fn golden_terminator_sphere() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();

    let off_frame = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    state.value_study.terminator_enabled = true;
    let on_frame = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    // Exterior backdrop and bright highlight pole must be unchanged; terminator band must shift blue (#4F7DF8)
    assert_eq!(pixel(&off_frame, 6, 6), pixel(&on_frame, 6, 6));
    let mut blue_shifted_pixels = 0_u32;
    for y in 52..204 {
        for x in 52..204 {
            let a = pixel(&off_frame, x, y);
            let b = pixel(&on_frame, x, y);
            if (b[2] as i32 - a[2] as i32) > 25 && b[2] > b[0] {
                blue_shifted_pixels += 1;
            }
        }
    }
    assert!(
        blue_shifted_pixels >= 40,
        "expected >=40 cobalt-shifted terminator pixels, found {blue_shifted_pixels}"
    );

    verify_or_update_golden("terminator_sphere.png", &on_frame);

    // Terminator highlight must remain visible ON TOP of OKLab grayscale value mode.
    state.value_study.value_mode = ValueMode::Oklab;
    let oklab_term = engine.render_to_rgba8(&state, 256, 256, false).unwrap();
    let mut oklab_cobalt_px = 0_u32;
    for y in 52..204 {
        for x in 52..204 {
            let p = pixel(&oklab_term, x, y);
            if p[2] as i32 > p[0] as i32 + 30 && p[2] > 120 {
                oklab_cobalt_px += 1;
            }
        }
    }
    assert!(
        oklab_cobalt_px >= 40,
        "expected >=40 cobalt terminator pixels while OKLab grayscale is active, found {oklab_cobalt_px}"
    );
}

#[test]
fn golden_squint_sphere() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();
    state.asset.asset_id = "proc_planar_head".to_string();

    let sharp = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    state.value_study.squint_enabled = true;
    state.value_study.squint_amount = 0.85;
    let squint = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    let grad_energy = |f: &RenderedFrame| -> f64 {
        let mut e = 0.0;
        for y in 1..(f.height - 1) {
            for x in 1..(f.width - 1) {
                let c = luma_u8(pixel(f, x, y));
                let r = luma_u8(pixel(f, x + 1, y));
                let d = luma_u8(pixel(f, x, y + 1));
                let dh = c - r;
                let dv = c - d;
                e += dh * dh + dv * dv;
            }
        }
        e
    };

    let e_sharp = grad_energy(&sharp);
    let e_squint = grad_energy(&squint);
    assert!(
        e_squint < e_sharp * 0.60,
        "Squint blur must reduce squared gradient energy (<60%): sharp={e_sharp:.1}, squint={e_squint:.1}"
    );

    verify_or_update_golden("squint_sphere.png", &squint);
}

#[test]
fn golden_calibrated_gray_backdrop_and_frame() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.ui.theme = Theme::DarkStudio;
    state.ui.calibrated_gray_backdrop = false;
    state.ui.calibrated_gray_frame = true;

    // First verify border frame is #808080 while interior exterior stays #1D1F24
    let framed_dark = engine.render_to_rgba8(&state, 256, 256, false).unwrap();
    let border_px = pixel(&framed_dark, 2, 2);
    let inner_bg = pixel(&framed_dark, 20, 20);
    assert!((border_px[0] as i32 - 128).abs() <= 1, "border frame must be #808080: {border_px:?}");
    assert!((inner_bg[0] as i32 - 29).abs() <= 1, "inner dark bg must remain #1D1F24: {inner_bg:?}");

    // Now Editorial Light (#808080 backdrop + frame)
    state.ui.theme = Theme::EditorialLight;
    state.ui.calibrated_gray_backdrop = true;
    state.ui.calibrated_gray_frame = true;
    let frame = engine.render_to_rgba8(&state, 256, 256, false).unwrap();
    let corner = pixel(&frame, 20, 20);
    assert!(
        (corner[0] as i32 - 128).abs() <= 1
            && (corner[1] as i32 - 128).abs() <= 1
            && (corner[2] as i32 - 128).abs() <= 1
            && corner[3] == 255,
        "calibrated gray backdrop must be (128,128,128,255): {corner:?}"
    );

    verify_or_update_golden("calibrated_gray_backdrop.png", &frame);
}

#[test]
fn golden_planar_head_skin_sss() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();
    state.asset.asset_id = "proc_planar_head".to_string();
    state.material.preset = MaterialPreset::SkinSss;
    state.material.albedo_srgb = "#E0B49D".to_string();
    state.material.roughness = 0.52;
    state.material.sss_weight = 0.85;

    let frame = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    // Mid-center planar facial area should exhibit warm skin scatter (R > B)
    let mut warm_pixels = 0_u32;
    for y in 90..166 {
        for x in 96..160 {
            let px = pixel(&frame, x, y);
            if px[0] > px[2] + 15 {
                warm_pixels += 1;
            }
        }
    }
    assert!(
        warm_pixels > 500,
        "Skin SSS planar head should exhibit warm R>B pixels, found {warm_pixels}"
    );

    verify_or_update_golden("planar_head_skin_sss.png", &frame);
}

#[test]
fn transparent_bg_export_preserves_alpha() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let state = HeliodonState::default();
    let frame = engine.render_to_rgba8(&state, 192, 192, true).unwrap();

    assert_eq!(pixel(&frame, 4, 4), [0, 0, 0, 0]);
    assert_eq!(pixel(&frame, 96, 96)[3], 255);
}

#[test]
fn unaligned_stride_347x513_has_no_shearing() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.value_study.value_mode = ValueMode::Silhouette;

    let frame = engine.render_to_rgba8(&state, 347, 513, true).unwrap();
    assert_eq!(frame.rgba8.len(), 347 * 513 * 4);

    // Silhouette of centered sphere must be horizontally symmetric around x = 173
    let y = 256;
    let mut left_extent = None;
    let mut right_extent = None;
    for x in 0..347_u32 {
        if pixel(&frame, x, y)[3] > 128 {
            if left_extent.is_none() {
                left_extent = Some(x);
            }
            right_extent = Some(x);
        }
    }
    let l = left_extent.expect("sphere visible on scanline") as i32;
    let r = right_extent.expect("sphere visible on scanline") as i32;
    let dist_l = 173 - l;
    let dist_r = r - 173;
    assert!(
        (dist_l - dist_r).abs() <= 2,
        "unaligned 347x513 readback sheared silhouette: left={dist_l}, right={dist_r}"
    );
}

#[test]
fn tier2_fallback_renders_cleanly() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig {
        force_tier2: true,
        ..Default::default()
    })
    .expect("headless Tier 2 GPU");

    assert_eq!(engine.tier().tier as u32, 2);
    assert_eq!(engine.tier().shadow_map_size, 512);

    let mut state = HeliodonState::default();
    state.ui.calibrated_gray_backdrop = true;
    let frame = engine.render_to_rgba8(&state, 160, 160, false).unwrap();
    assert_eq!(frame.tier_level, 2);
    let corner = pixel(&frame, 8, 8);
    assert!((corner[0] as i32 - 128).abs() <= 1, "Tier 2 #808080 backdrop mismatch: {corner:?}");
}

#[test]
fn test_planar_terminator_no_wireframe() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();
    state.asset.asset_id = "proc_planar_head".to_string();
    state.material.planar_shading = true;
    state.value_study.terminator_enabled = false;

    let off = engine.render_to_rgba8(&state, 256, 256, false).unwrap();
    state.value_study.terminator_enabled = true;
    let on = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    // Check strongly lit upper-right region (N.L > 0.35): < 0.5% false Terminator pixels.
    let mut lit_pixels = 0_u32;
    let mut false_term_pixels = 0_u32;
    for y in 74..122_u32 {
        for x in 132..172_u32 {
            let a = pixel(&off, x, y);
            let b = pixel(&on, x, y);
            // Exclude backdrop pixels (#1D1F24)
            if luma_u8(a) > 45.0 {
                lit_pixels += 1;
                if (b[2] as i32 - a[2] as i32) > 25 && b[2] > b[0] {
                    false_term_pixels += 1;
                }
            }
        }
    }
    assert!(lit_pixels > 150, "expected >=150 lit planar pixels, got {lit_pixels}");
    let false_pct = (false_term_pixels as f64 / lit_pixels as f64) * 100.0;
    assert!(
        false_pct < 0.5,
        "Planar/Asaro Terminator leaked onto lit faces: {false_term_pixels}/{lit_pixels} ({false_pct:.2}%)"
    );

    // Ensure the actual terminator band across the planar head still renders cleanly.
    let mut band_pixels = 0_u32;
    for y in 52..204_u32 {
        for x in 52..204_u32 {
            let a = pixel(&off, x, y);
            let b = pixel(&on, x, y);
            if (b[2] as i32 - a[2] as i32) > 25 && b[2] > b[0] {
                band_pixels += 1;
            }
        }
    }
    assert!(
        band_pixels >= 30,
        "expected >=30 terminator pixels on planar head, found {band_pixels}"
    );
}

#[test]
fn flip_h_and_diegetic_gizmo_pass_render_cleanly() {
    use formcore::GizmoController;

    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();

    let mut gizmo = GizmoController::default();
    gizmo.cursor_inside = true;
    gizmo.sync_immediate(&state);
    let front_u = gizmo.build_gizmo_uniforms(&state, 0);
    let back_u = gizmo.build_gizmo_uniforms(&state, 1);

    let normal = engine
        .render_full_to_rgba8(&state, None, Some((&front_u, &back_u)), 256, 256, 1.0, false)
        .unwrap();
    state.camera.flip_h = true;
    let flipped = engine
        .render_full_to_rgba8(&state, None, Some((&front_u, &back_u)), 256, 256, 1.0, false)
        .unwrap();

    // Lit upper-right quadrant before Flip H must become upper-left after Flip H.
    let norm_ur = rect_mean_luma(&normal, 134, 82, 168, 118);
    let flip_ul = rect_mean_luma(&flipped, 88, 82, 122, 118);
    assert!(
        (norm_ur - flip_ul).abs() < 6.0,
        "Flip H should mirror illumination horizontally: norm_ur={norm_ur:.1}, flip_ul={flip_ul:.1}"
    );
}

#[test]
fn no_self_shadowing_at_direct_incidence_low_elevation() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    for (az, el, rx0, ry0, rx1, ry1) in [
        (45.0_f32, 42.0_f32, 152_u32, 64_u32, 184_u32, 96_u32),
        (75.0_f32, 0.0_f32, 178_u32, 110_u32, 206_u32, 146_u32),
    ] {
        let mut state = HeliodonState::default();
        state.lighting.hdri.intensity = 0.0;
        state.lighting.lights[0].azimuth_deg = az;
        state.lighting.lights[0].elevation_deg = el;
        state.lighting.lights[0].intensity = 2.8;
        state.lighting.lights[0].casts_shadow = true;
        let with_shadow = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

        state.lighting.lights[0].casts_shadow = false;
        let no_shadow = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

        let mut max_diff = 0.0_f64;
        for y in ry0..ry1 {
            for x in rx0..rx1 {
                let a = luma_u8(pixel(&no_shadow, x, y));
                let b = luma_u8(pixel(&with_shadow, x, y));
                max_diff = max_diff.max((a - b).abs());
            }
        }
        assert!(
            max_diff < 2.0,
            "self-shadowing detected at (az={az}, el={el}): max pixel luma diff {max_diff:.2}"
        );
    }
}

#[test]
fn matte_clay_has_no_excessive_grazing_reflection() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.lighting.lights[0].muted = true;
    state.lighting.hdri.intensity = 0.6;
    state.material.preset = MaterialPreset::MatteClay;
    state.material.roughness = 0.88;
    state.material.fresnel_rim_weight = 0.0;

    let frame = engine.render_to_rgba8(&state, 256, 256, false).unwrap();
    let center_luma = rect_mean_luma(&frame, 116, 116, 140, 140);

    // Sample grazing ring (radius 72..82 px from center 128,128)
    let mut rim_sum = 0.0_f64;
    let mut rim_count = 0_u32;
    for y in 42..214_u32 {
        for x in 42..214_u32 {
            let dx = x as f32 - 128.0;
            let dy = y as f32 - 128.0;
            let r = (dx * dx + dy * dy).sqrt();
            if (72.0..=82.0).contains(&r) {
                rim_sum += luma_u8(pixel(&frame, x, y));
                rim_count += 1;
            }
        }
    }
    let rim_luma = rim_sum / rim_count.max(1) as f64;
    assert!(
        rim_luma <= center_luma + 3.0,
        "Matte Clay grazing rim ({rim_luma:.1}) should not glow brighter than center ({center_luma:.1})"
    );
}

#[test]
fn zero_hdri_and_zero_light_renders_true_black_shadow() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.lighting.lights[0].muted = true;
    state.lighting.hdri.intensity = 0.0;

    let frame = engine.render_to_rgba8(&state, 160, 160, false).unwrap();
    let center = pixel(&frame, 80, 80);
    assert!(
        luma_u8(center) < 4.0,
        "expected near-black unlit sphere (<4 LSB), got {center:?}"
    );
}

#[test]
fn agx_and_neutral_midgray_alignment() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();

    state.value_study.tonemap = TonemapMode::Agx;
    let agx = engine.render_to_rgba8(&state, 192, 192, false).unwrap();

    state.value_study.tonemap = TonemapMode::Neutral;
    let neutral = engine.render_to_rgba8(&state, 192, 192, false).unwrap();

    let agx_center = rect_mean_luma(&agx, 84, 84, 108, 108);
    let neutral_center = rect_mean_luma(&neutral, 84, 84, 108, 108);
    assert!(
        (agx_center - neutral_center).abs() < 25.0,
        "AgX ({agx_center:.1}) and Neutral ({neutral_center:.1}) diverged (possible EOTF mismatch)"
    );
}

#[test]
fn ground_plane_shadow_not_clipped_at_low_elevation() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.asset.ground_plane_enabled = true;
    state.camera.distance = 7.5;
    state.lighting.hdri.intensity = 0.15;
    state.lighting.lights[0].azimuth_deg = 70.0;
    state.lighting.lights[0].elevation_deg = 35.0;
    state.lighting.lights[0].intensity = 3.0;

    state.lighting.lights[0].casts_shadow = false;
    let no_shadow = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    state.lighting.lights[0].casts_shadow = true;
    let with_shadow = engine.render_to_rgba8(&state, 256, 256, false).unwrap();

    let mut max_darkening = 0.0_f64;
    for y in 160..225_u32 {
        for x in 20..120_u32 {
            let d = luma_u8(pixel(&no_shadow, x, y)) - luma_u8(pixel(&with_shadow, x, y));
            max_darkening = max_darkening.max(d);
        }
    }
    assert!(
        max_darkening > 10.0,
        "expected cast shadow on ground plane at low elevation (delta > 10), got {max_darkening:.2}"
    );
}

#[test]
fn transparent_viewport_renders_floating_gizmo_outside_mesh() {
    use formcore::gizmo_controller::{effective_orbit_radius, GizmoController};
    use formcore::state::{spherical_to_dir, StateController};

    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).expect("headless GPU");
    let mut state = HeliodonState::default();
    state.apply_classic_preset("classic_rembrandt").unwrap();
    state.ui.gizmos_visible = true;

    let gizmos = GizmoController::default();
    let front_u = gizmos.build_gizmo_uniforms(&state, 0);
    let back_u = gizmos.build_gizmo_uniforms(&state, 1);

    let with_gizmo = engine
        .render_full_to_rgba8(&state, None, Some((&front_u, &back_u)), 256, 256, 1.0, true)
        .unwrap();
    let without_gizmo = engine
        .render_full_to_rgba8(&state, None, None, 256, 256, 1.0, true)
        .unwrap();

    // Background corner stays strictly transparent
    assert_eq!(pixel(&with_gizmo, 0, 0)[3], 0);

    // Project key light orb center to screen coords
    let key = &state.lighting.lights[0];
    let pos = spherical_to_dir(key.azimuth_deg, key.elevation_deg) * effective_orbit_radius(&state);
    let ctrl = StateController::new(state);
    let m = ctrl.build_camera_uniforms(256, 256, 1.0).view_proj;
    let cx = m[0][0] * pos.x + m[1][0] * pos.y + m[2][0] * pos.z + m[3][0];
    let cy = m[0][1] * pos.x + m[1][1] * pos.y + m[2][1] * pos.z + m[3][1];
    let cw = m[0][3] * pos.x + m[1][3] * pos.y + m[2][3] * pos.z + m[3][3];
    let gx = ((cx / cw * 0.5 + 0.5) * 256.0).round().clamp(4.0, 251.0) as u32;
    let gy = ((0.5 - (cy / cw) * 0.5) * 256.0).round().clamp(4.0, 251.0) as u32;

    let mut max_gizmo_alpha = 0_u8;
    for y in (gy - 3)..=(gy + 3) {
        for x in (gx - 3)..=(gx + 3) {
            max_gizmo_alpha = max_gizmo_alpha.max(pixel(&with_gizmo, x, y)[3]);
        }
    }
    assert!(
        max_gizmo_alpha >= 120,
        "expected visible floating light gizmo on transparent viewport near ({gx},{gy}), max alpha={max_gizmo_alpha}"
    );
    assert_eq!(
        pixel(&without_gizmo, gx, gy)[3],
        0,
        "PNG snapshot without gizmos must stay transparent at ({gx},{gy})"
    );
}
