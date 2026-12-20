//! Repeatable `--release` timing harness for ProjectY performance benchmarks.
//! Run with: `cargo test -p formcore-io --release --test perf_bench -- --ignored --nocapture`

use std::hint::black_box;
use std::time::Instant;

use formcore::hand_rig::{solve_thumb_ik_world, HandPoseState};
use formcore::hdri::{build_prefiltered_ibl, cached_procedural_ibl, generate_procedural_hdri};
use formcore::sss_lut::{cached_penner_sss_lut, generate_penner_sss_lut};
use formcore::state::{StateController, ValueMode};
use formcore::{FormCoreEngine, GizmoController, HeadlessConfig, HeliodonState};
use formcore_io::{load_builtin_mesh_and_hand_rig, load_builtin_shared};
use glam::Vec3;

#[test]
#[ignore]
fn perf_baseline_suite() {
    // 1. SSS LUT
    let t0 = Instant::now();
    let lut = generate_penner_sss_lut();
    let sss_ms = t0.elapsed().as_secs_f64() * 1000.0;
    black_box(lut.len());

    // 2. Procedural HDRI + IBL prefilter (matching FormCoreEngine dimensions)
    let t0 = Instant::now();
    let raw_hdri = generate_procedural_hdri(0, 256, 128);
    let ibl = build_prefiltered_ibl(256, 128, &raw_hdri, 256, 128);
    let hdri_ms = t0.elapsed().as_secs_f64() * 1000.0;
    black_box(ibl.irrad_pixels.len());

    // 3. Built-in model switching (hand_right x 5)
    let t0 = Instant::now();
    let mut last_mesh = None;
    let mut last_rig = None;
    for _ in 0..5 {
        let loaded = load_builtin_mesh_and_hand_rig("hand_right")
            .unwrap()
            .unwrap();
        last_mesh = Some(loaded.0);
        last_rig = loaded.1;
    }
    let switch_ms = (t0.elapsed().as_secs_f64() * 1000.0) / 5.0;
    let mesh = last_mesh.unwrap();
    let rig = last_rig.unwrap();

    // 4. Headless 1280x720 renders (cold/full dirty vs orbit vs post vs gizmo fade)
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).unwrap();
    engine.set_mesh(&mesh).unwrap();
    let mut state = HeliodonState::default();
    state.asset.asset_id = "hand_right".to_string();
    // Warmup 1 frame (targets + HDRI 0)
    let _ = engine.render_to_rgba8(&state, 1280, 720, false).unwrap();

    let mut gizmos = GizmoController::default();

    // 4a. Light-change (full dirty)
    let t0 = Instant::now();
    for i in 0..10 {
        state.lighting.lights[0].azimuth_deg = 25.0 + (i as f32) * 3.0;
        let f = engine.render_to_rgba8(&state, 1280, 720, false).unwrap();
        black_box(f.rgba8.len());
    }
    let render_full_ms = (t0.elapsed().as_secs_f64() * 1000.0) / 10.0;

    // 4b. Camera-orbit-only
    let t0 = Instant::now();
    for i in 0..10 {
        state.camera.yaw_deg = 15.0 + (i as f32) * 4.0;
        let f = engine.render_to_rgba8(&state, 1280, 720, false).unwrap();
        black_box(f.rgba8.len());
    }
    let render_orbit_ms = (t0.elapsed().as_secs_f64() * 1000.0) / 10.0;

    // 4c. Post-process-only (Squint + Notan)
    let t0 = Instant::now();
    for i in 0..10 {
        state.value_study.squint_enabled = i % 2 == 0;
        state.value_study.value_mode = if i % 2 == 0 {
            ValueMode::Notan3t
        } else {
            ValueMode::Oklab
        };
        let f = engine.render_to_rgba8(&state, 1280, 720, false).unwrap();
        black_box(f.rgba8.len());
    }
    let render_post_ms = (t0.elapsed().as_secs_f64() * 1000.0) / 10.0;
    state.value_study.squint_enabled = false;
    state.value_study.value_mode = ValueMode::Off;

    // 4d. Gizmo fade-only
    let t0 = Instant::now();
    for i in 0..10 {
        let g0 = gizmos.build_gizmo_uniforms(&state, 0);
        let g1 = gizmos.build_gizmo_uniforms(&state, 1);
        let f = engine
            .render_full_to_rgba8
                (&state,
                None,
                Some((&g0, &g1)),
                1280,
                720,
                1.0,
                false,
            )
            .unwrap();
        black_box((i, f.rgba8.len()));
    }
    let render_gizmo_ms = (t0.elapsed().as_secs_f64() * 1000.0) / 10.0;

    // 5. place_highlight_on_mesh (1 warmup builds BVH once; timed loop measures steady-state traversal)
    let mut ctrl = StateController::new(state.clone());
    let _warm_hit = gizmos.place_highlight_on_mesh(&mut ctrl, &mesh, 600.0, 360.0, 1280.0, 720.0, 0);
    let t0 = Instant::now();
    for i in 0..20 {
        let x = 600.0 + (i as f32) * 3.0;
        let hit = gizmos.place_highlight_on_mesh(&mut ctrl, &mesh, x, 360.0, 1280.0, 720.0, 0);
        black_box(hit);
    }
    let raycast_us = (t0.elapsed().as_secs_f64() * 1_000_000.0) / 20.0;

    // 6. solve_thumb_ik_world
    let mut pose = HandPoseState::default();
    let t0 = Instant::now();
    for i in 0..20 {
        let target = Vec3::new(0.18 + (i as f32) * 0.002, 0.05, 0.12);
        let err = solve_thumb_ik_world(&rig, &mut pose, &state.asset.turntable_deg, target);
        black_box(err);
    }
    let ik_us = (t0.elapsed().as_secs_f64() * 1_000_000.0) / 20.0;

    // 7. Steady-state cached lookups (after 1 warmup)
    let _ = cached_penner_sss_lut();
    let _ = cached_procedural_ibl(0, 256, 128);
    let _ = load_builtin_shared("hand_right");

    let t0 = Instant::now();
    for _ in 0..1000 {
        black_box(cached_penner_sss_lut().len());
    }
    let sss_cached_us = (t0.elapsed().as_secs_f64() * 1_000_000.0) / 1000.0;

    let t0 = Instant::now();
    for _ in 0..100 {
        black_box(cached_procedural_ibl(0, 256, 128).irrad_pixels.len());
    }
    let hdri_cached_us = (t0.elapsed().as_secs_f64() * 1_000_000.0) / 100.0;

    let t0 = Instant::now();
    for _ in 0..100 {
        let shared = load_builtin_shared("hand_right").unwrap().unwrap();
        black_box(shared.0.vertices.len());
    }
    let switch_shared_us = (t0.elapsed().as_secs_f64() * 1_000_000.0) / 100.0;

    println!(
        "PERF_METRICS|sss_ms={sss_ms:.3}|hdri_ms={hdri_ms:.3}|switch_ms={switch_ms:.3}|render_full_ms={render_full_ms:.3}|render_orbit_ms={render_orbit_ms:.3}|render_post_ms={render_post_ms:.3}|render_gizmo_ms={render_gizmo_ms:.3}|raycast_us={raycast_us:.1}|ik_us={ik_us:.1}"
    );
    println!(
        "PERF_CACHED|sss_cached_us={sss_cached_us:.3}|hdri_cached_us={hdri_cached_us:.3}|switch_shared_us={switch_shared_us:.3}"
    );
}
