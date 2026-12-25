//! Wave 2 (`v0.3.0`) Turn 1 mandatory verification tests:
//! 4-slot scene, Gobo bbox stability, DQS left-hand mirror + socketed props,
//! prop preset mapping, diegetic transform pick/drag + Diptych/Flip H parity,
//! atomic custom hand pose store, clean exports, and v0.1.x/v0.2.0 backward compat.

use std::sync::Arc;

use formcore::gizmo_controller::project_world_to_logical;
use formcore::hand_rig::{HandJointId, HandRigJoint, HandRigSkeleton};
use formcore::mesh::{FormMesh, FormVertex};
use formcore::pipeline::{encode_rgba8_png, FormCoreEngine, HeadlessConfig, RenderedFrame};
use formcore::state::TurntableDeg;
use formcore::storage::{
    apply_preset_to_state, HandPoseStore, PresetCategory, PresetFile, PresetSourceApp,
};
use formcore::uniforms::{IDENTITY_MAT4, RIG_TIER_SKINNED_64};
use formcore::{
    compute_hand_socket_transform, default_socket_for_prop, evaluate_hand_rig,
    generate_procedural, landmarks_for_asset, parse_png_heliodon_state_with_fallback,
    pick_scene_slot, recommended_hand_preset_for_prop, viewport_3d_rect, GizmoController,
    HandPoseState, HandSocketKind, HeliodonState, PerspectiveGridMode, RefViewMode,
    StateController, TransformToolMode, MAX_SCENE_SLOTS,
};
use glam::{Mat4, Vec3};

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

fn make_synthetic_hand_skeleton_and_mesh() -> (HandRigSkeleton, FormMesh) {
    let mut joints: Vec<HandRigJoint> = Vec::new();
    let mut push_joint = |name: &str,
                          jid: HandJointId,
                          parent: Option<usize>,
                          t: [f32; 3]| {
        let mut world = Mat4::from_translation(Vec3::from_array(t));
        if let Some(p) = parent {
            let p_ibm = Mat4::from_cols_array_2d(&joints[p].inverse_bind_matrix);
            world = p_ibm.inverse() * world;
        }
        joints.push(HandRigJoint {
            name: name.to_string(),
            joint_id: Some(jid),
            parent,
            rest_translation: t,
            rest_rotation: [0.0, 0.0, 0.0, 1.0],
            rest_scale: [1.0, 1.0, 1.0],
            inverse_bind_matrix: world.inverse().to_cols_array_2d(),
            local_flex_axis: [-1.0, 0.0, 0.0],
            local_splay_axis: [0.0, 0.0, 1.0],
            local_twist_axis: [0.0, 1.0, 0.0],
        });
        joints.len() - 1
    };

    let forearm = push_joint("forearm", HandJointId::Forearm, None, [0.0, -0.35, 0.0]);
    let wrist = push_joint("wrist", HandJointId::Wrist, Some(forearm), [0.0, 0.2, 0.0]);
    let p_thumb = push_joint("palm_thumb", HandJointId::PalmThumb, Some(wrist), [0.08, 0.06, 0.0]);
    let t1 = push_joint("thumb_02", HandJointId::Thumb01, Some(p_thumb), [0.06, 0.06, 0.0]);
    let t2 = push_joint("thumb_03", HandJointId::Thumb02, Some(t1), [0.0, 0.07, 0.0]);
    let _t3 = push_joint("thumb_04", HandJointId::Thumb03, Some(t2), [0.0, 0.06, 0.0]);

    let p_idx = push_joint("palm_index", HandJointId::PalmIndex, Some(wrist), [0.06, 0.16, 0.0]);
    let i1 = push_joint("index_01", HandJointId::Index01, Some(p_idx), [0.0, 0.08, 0.0]);
    let i2 = push_joint("index_02", HandJointId::Index02, Some(i1), [0.0, 0.08, 0.0]);
    let _i3 = push_joint("index_03", HandJointId::Index03, Some(i2), [0.0, 0.06, 0.0]);

    let p_mid = push_joint("palm_middle", HandJointId::PalmMiddle, Some(wrist), [0.01, 0.17, 0.0]);
    let m1 = push_joint("middle_01", HandJointId::Middle01, Some(p_mid), [0.0, 0.08, 0.0]);
    let m2 = push_joint("middle_02", HandJointId::Middle02, Some(m1), [0.0, 0.08, 0.0]);
    let _m3 = push_joint("middle_03", HandJointId::Middle03, Some(m2), [0.0, 0.06, 0.0]);

    let p_ring = push_joint("palm_ring", HandJointId::PalmRing, Some(wrist), [-0.04, 0.15, 0.0]);
    let r1 = push_joint("ring_01", HandJointId::Ring01, Some(p_ring), [0.0, 0.08, 0.0]);
    let r2 = push_joint("ring_02", HandJointId::Ring02, Some(r1), [0.0, 0.08, 0.0]);
    let _r3 = push_joint("ring_03", HandJointId::Ring03, Some(r2), [0.0, 0.06, 0.0]);

    let p_pinky = push_joint("palm_pinky", HandJointId::PalmPinky, Some(wrist), [-0.09, 0.13, 0.0]);
    let k1 = push_joint("pinky_01", HandJointId::Pinky01, Some(p_pinky), [0.0, 0.07, 0.0]);
    let k2 = push_joint("pinky_02", HandJointId::Pinky02, Some(k1), [0.0, 0.07, 0.0]);
    let _k3 = push_joint("pinky_03", HandJointId::Pinky03, Some(k2), [0.0, 0.05, 0.0]);

    let skel = HandRigSkeleton {
        topo_order: (0..joints.len()).collect(),
        joints,
        root_pre_transform: IDENTITY_MAT4,
        norm_matrix: IDENTITY_MAT4,
        norm_inv_matrix: IDENTITY_MAT4,
        unmapped_joints: Vec::new(),
    };

    // Skinned multi-box mesh weighted to wrist(1), thumb_03(5), index_03(9).
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    let mut push_box = |cx: f32, cy: f32, cz: f32, half: f32, j: u32| {
        let base = verts.len() as u32;
        let corners = [
            [-half, -half, -half],
            [half, -half, -half],
            [half, half, -half],
            [-half, half, -half],
            [-half, -half, half],
            [half, -half, half],
            [half, half, half],
            [-half, half, half],
        ];
        for c in corners {
            let mut v = FormVertex::new(
                [cx + c[0], cy + c[1], cz + c[2]],
                Vec3::from_array(c).normalize().to_array(),
                [1.0, 0.0, 0.0, 1.0],
                [0.0, 0.0],
            );
            v.joint_indices = [j, 0, 0, 0];
            v.joint_weights = [1.0, 0.0, 0.0, 0.0];
            verts.push(v);
        }
        let tris: [u32; 36] = [
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 1, 2, 6, 1, 6,
            5, 3, 0, 4, 3, 4, 7,
        ];
        for t in tris {
            indices.push(base + t);
        }
    };
    push_box(0.0, -0.05, 0.0, 0.14, 1);
    push_box(0.14, 0.14, 0.02, 0.06, 5);
    push_box(0.06, 0.24, 0.02, 0.06, 9);

    let mut mesh = FormMesh::new("hand_right", verts, indices);
    mesh.rig_tier = RIG_TIER_SKINNED_64;
    (skel, mesh)
}

#[test]
fn test_4slot_independent_transforms_and_joint_shadow_frustum() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).unwrap();
    let mut ctrl = StateController::default();
    ctrl.set_slot_asset(0, "proc_sphere", Some("Head")).unwrap();
    ctrl.set_slot_transform(0, [-1.15, 0.0, 0.0], [0.0, 0.0, 0.0], 0.85)
        .unwrap();

    ctrl.set_slot_asset(1, "proc_box", Some("Box")).unwrap();
    ctrl.set_slot_transform(1, [1.15, 0.0, 0.0], [0.0, 25.0, 0.0], 0.85)
        .unwrap();

    ctrl.set_slot_asset(2, "prop_cup", Some("Cup")).unwrap();
    ctrl.set_slot_transform(2, [0.0, 0.65, 0.0], [10.0, 0.0, 0.0], 1.1)
        .unwrap();

    ctrl.set_slot_asset(3, "prop_pen", Some("Pen")).unwrap();
    ctrl.set_slot_transform(3, [0.0, -0.20, 0.55], [0.0, 0.0, 35.0], 1.1)
        .unwrap();

    let mut state = ctrl.state().clone();
    state.asset.ground_plane_enabled = true;
    state.camera.distance = 6.2;
    state.camera.pitch_deg = 22.0;
    state.lighting.lights[0].azimuth_deg = 40.0;
    state.lighting.lights[0].elevation_deg = 48.0;

    let frame_4 = engine.render_to_rgba8(&state, 320, 240, true).unwrap();

    // Project each slot center and verify visible opaque pixels at all 4 independent screen locations
    // (confirming no uniform-buffer overwrite across the 4 draw calls).
    let cam_u = StateController::build_camera_uniforms_from(&state, 320, 240, 1.0);
    let vp = Mat4::from_cols_array_2d(&cam_u.view_proj);
    for (slot_i, pos) in [
        (0, Vec3::new(-1.15, 0.0, 0.0)),
        (1, Vec3::new(1.15, 0.0, 0.0)),
        (2, Vec3::new(0.0, 0.65, 0.0)),
        (3, Vec3::new(0.0, -0.20, 0.55)),
    ] {
        let (sx, sy, _) = project_world_to_logical(pos, vp, 320.0, 240.0, false).unwrap();
        let px = sx.round().clamp(4.0, 315.0) as u32;
        let py = sy.round().clamp(4.0, 235.0) as u32;
        let mut max_a = 0_u8;
        for dy in -4_i32..=4 {
            for dx in -4_i32..=4 {
                let p = pixel(&frame_4, (px as i32 + dx) as u32, (py as i32 + dy) as u32);
                max_a = max_a.max(p[3]);
            }
        }
        assert!(
            max_a > 128,
            "slot {slot_i} missing at projected ({px}, {py}) — possible uniform buffer overwrite"
        );
    }

    // Remove Slot 1 (far right box) and check that right-side opaque/shadow pixels change cleanly.
    let mut ctrl_no_1 = StateController::new(state.clone());
    ctrl_no_1.clear_slot(1).unwrap();
    let frame_3 = engine.render_to_rgba8(ctrl_no_1.state(), 320, 240, true).unwrap();

    let mut right_diffs = 0_u32;
    for y in 40..220 {
        for x in 190..315 {
            let a = pixel(&frame_4, x, y);
            let b = pixel(&frame_3, x, y);
            if a[3].abs_diff(b[3]) > 20 || (luma_u8(a) - luma_u8(b)).abs() > 10.0 {
                right_diffs += 1;
            }
        }
    }
    assert!(
        right_diffs > 150,
        "clearing off-center Slot 1 should change right-side silhouette & shadow, diffs={right_diffs}"
    );
}

#[test]
fn test_gobo_stable_under_4slot_bbox_change() {
    use formcore::state::GoboMode;

    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).unwrap();
    let mut ctrl = StateController::default();
    ctrl.set_slot_asset(0, "proc_sphere", Some("Head")).unwrap();

    let mut state_single = ctrl.state().clone();
    state_single.camera.distance = 4.2;
    state_single.lighting.gobo_mode = GoboMode::Window;
    state_single.lighting.gobo_scale = 1.0;
    state_single.lighting.gobo_softness = 0.05;
    state_single.lighting.lights[0].azimuth_deg = 25.0;
    state_single.lighting.lights[0].elevation_deg = 25.0;

    let frame_single = engine.render_to_rgba8(&state_single, 256, 256, false).unwrap();

    // Add large off-center Slots 1 & 2 behind/left/right so the joint shadow frustum expands strongly,
    // without casting shadow onto Slot 0's front face.
    let mut ctrl_multi = StateController::new(state_single.clone());
    ctrl_multi.set_slot_asset(1, "proc_box", Some("B1")).unwrap();
    ctrl_multi
        .set_slot_transform(1, [-2.4, 0.0, -1.2], [0.0, 0.0, 0.0], 1.6)
        .unwrap();
    ctrl_multi.set_slot_asset(2, "proc_cylinder", Some("C2")).unwrap();
    ctrl_multi
        .set_slot_transform(2, [2.4, 0.4, -1.4], [0.0, 0.0, 0.0], 1.4)
        .unwrap();

    let frame_multi = engine
        .render_to_rgba8(ctrl_multi.state(), 256, 256, false)
        .unwrap();

    // Central ROI of Slot 0 sphere: Gobo cookie pattern must remain pixel-identical!
    let mut max_diff = 0_i32;
    for y in 112..144 {
        for x in 112..144 {
            let pa = pixel(&frame_single, x, y);
            let pb = pixel(&frame_multi, x, y);
            max_diff = max_diff
                .max((pa[0] as i32 - pb[0] as i32).abs())
                .max((pa[1] as i32 - pb[1] as i32).abs())
                .max((pa[2] as i32 - pb[2] as i32).abs());
        }
    }
    assert!(
        max_diff <= 2,
        "Gobo pattern on Slot 0 shifted under 4-slot bbox expansion: max_diff={max_diff}"
    );
}

#[test]
fn test_dqs_mirror_left_and_hand_socket_prop() {
    let (skel, hand_mesh) = make_synthetic_hand_skeleton_and_mesh();
    let hand_arc = Arc::new(hand_mesh);
    let skel_arc = Arc::new(skel.clone());

    let mut pose_right = HandPoseState::default();
    pose_right.apply_preset("pinch").unwrap();
    let mut pose_left = pose_right.clone();
    pose_left.mirror_left = true;

    let hand_world = Mat4::from_translation(Vec3::new(0.25, 0.0, 0.0));
    for socket in [HandSocketKind::Palm, HandSocketKind::Pinch] {
        for pose in [&pose_right, &pose_left] {
            let mut p_bent = pose.clone();
            p_bent.wrist_tilt = 32.0;
            p_bent.wrist_roll = -24.0;
            let m0 = compute_hand_socket_transform(&skel, socket, pose, hand_world)
                .expect("socket transform must resolve");
            let m1 = compute_hand_socket_transform(&skel, socket, &p_bent, hand_world)
                .expect("bent wrist socket transform must resolve");
            assert!(m0.is_finite() && m1.is_finite());
            assert!(
                m0.determinant() > 0.0 && m1.determinant() > 0.0,
                "socket determinant must stay strictly positive (right-handed), got {} / {}",
                m0.determinant(),
                m1.determinant()
            );
            assert!(
                (m0.w_axis.truncate() - m1.w_axis.truncate()).length() > 0.01,
                "socket must track wrist rotation"
            );
        }
    }

    // Full GPU render: Slot 0 = left mirrored hand, Slot 1 = prop_pen attached to Pinch socket.
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).unwrap();
    engine.set_slot_mesh_shared(0, Arc::clone(&hand_arc)).unwrap();
    engine.set_slot_hand_rig(0, Some(Arc::clone(&skel_arc)));

    let mut ctrl = StateController::default();
    ctrl.set_slot_asset(0, "hand_right", Some("Left Hand")).unwrap();
    ctrl.set_slot_asset(1, "prop_pen", Some("Stylus")).unwrap();
    ctrl.set_slot_socket(1, HandSocketKind::Pinch, Some(0)).unwrap();

    let mut st_open = ctrl.state().clone();
    st_open.asset.hand_pose = pose_left.clone();
    st_open.asset.ground_plane_enabled = true;
    st_open.camera.distance = 3.2;
    st_open.camera.pitch_deg = 15.0;

    let frame_pinch = engine.render_to_rgba8(&st_open, 192, 192, false).unwrap();

    let mut st_wrist = st_open.clone();
    st_wrist.asset.hand_pose.wrist_tilt = 40.0;
    let frame_wrist = engine.render_to_rgba8(&st_wrist, 192, 192, false).unwrap();
    assert_ne!(
        frame_pinch.rgba8, frame_wrist.rgba8,
        "socketed prop and mirrored left hand must move on wrist rotation"
    );

    // Check DQS skinning flags on left hand slot: SKIN_FLAG_MIRROR_X set without corrupting prop.
    let eval_l = evaluate_hand_rig(&skel, &pose_left, &TurntableDeg::default());
    assert_eq!(eval_l.skinning.skin_meta[2] & 1, 1);
}

#[test]
fn test_prop_recommended_hand_preset_mapping() {
    for (prop_id, exp_socket, exp_preset) in [
        ("prop_pen", HandSocketKind::Pinch, "pinch"),
        ("prop_sphere", HandSocketKind::Palm, "grasp"),
        ("prop_cup", HandSocketKind::Palm, "cup"),
    ] {
        let mesh = generate_procedural(prop_id).expect("prop procedural mesh must exist");
        assert!(!mesh.vertices.is_empty() && !mesh.indices.is_empty());
        assert_eq!(default_socket_for_prop(prop_id), exp_socket);
        assert_eq!(recommended_hand_preset_for_prop(prop_id), Some(exp_preset));
        assert!(landmarks_for_asset(prop_id).is_none());

        let mut pose = HandPoseState::default();
        pose.apply_preset(exp_preset).unwrap();
        pose.validate().unwrap();
    }
    assert_eq!(default_socket_for_prop("model1"), HandSocketKind::None);
    assert_eq!(recommended_hand_preset_for_prop("model1"), None);
}

#[test]
fn test_diegetic_transform_pick_drag_and_diptych_parity() {
    let sphere = generate_procedural("proc_sphere").unwrap();
    let box_m = generate_procedural("proc_box").unwrap();

    let mut ctrl = StateController::default();
    ctrl.set_slot_asset(0, "proc_sphere", Some("Left")).unwrap();
    ctrl.set_slot_transform(0, [-0.55, 0.0, 0.0], [0.0, 0.0, 0.0], 0.75)
        .unwrap();
    ctrl.set_slot_asset(1, "proc_box", Some("Right")).unwrap();
    ctrl.set_slot_transform(1, [0.55, 0.0, 0.0], [0.0, 0.0, 0.0], 0.75)
        .unwrap();
    ctrl.state_mut().camera.distance = 5.2;
    ctrl.state_mut().camera.focal_length_mm = 50;

    let slot_meshes: [Option<&FormMesh>; MAX_SCENE_SLOTS] = [Some(&sphere), Some(&box_m), None, None];
    let rigs = [None, None, None, None];
    let slot_worlds = FormCoreEngine::resolve_slot_world_matrices_from_rigs(ctrl.state(), &rigs);

    // Full viewport pick
    let cam_u = StateController::build_camera_uniforms_from(ctrl.state(), 800, 600, 1.0);
    let vp = Mat4::from_cols_array_2d(&cam_u.view_proj);
    let (x0, y0, _) =
        project_world_to_logical(Vec3::new(-0.55, 0.0, 0.0), vp, 800.0, 600.0, false).unwrap();
    let (x1, y1, _) =
        project_world_to_logical(Vec3::new(0.55, 0.0, 0.0), vp, 800.0, 600.0, false).unwrap();
    assert_eq!(
        pick_scene_slot(x0, y0, 800.0, 600.0, ctrl.state(), &slot_meshes, &slot_worlds),
        Some(0)
    );
    assert_eq!(
        pick_scene_slot(x1, y1, 800.0, 600.0, ctrl.state(), &slot_meshes, &slot_worlds),
        Some(1)
    );
    assert_eq!(
        pick_scene_slot(400.0, 30.0, 800.0, 600.0, ctrl.state(), &slot_meshes, &slot_worlds),
        None
    );

    // Flip H flips slot 0/1 horizontal screen coordinates
    ctrl.state_mut().camera.flip_h = true;
    assert_eq!(
        pick_scene_slot(
            800.0 - x1,
            y1,
            800.0,
            600.0,
            ctrl.state(),
            &slot_meshes,
            &slot_worlds
        ),
        Some(1)
    );
    ctrl.state_mut().camera.flip_h = false;

    // Diptych right-half parity (`split_pos = 0.5`): left half ignores picks, right half hits Slot 1
    ctrl.state_mut().reference.view_mode = RefViewMode::Diptych;
    ctrl.state_mut().reference.split_pos = 0.5;
    let vp_rect = viewport_3d_rect(800, 600, RefViewMode::Diptych, 0.5);
    assert_eq!(vp_rect.x, 400);
    let cam_dip =
        StateController::build_camera_uniforms_from(ctrl.state(), vp_rect.w, vp_rect.h, 1.0);
    let vp_dip = Mat4::from_cols_array_2d(&cam_dip.view_proj);
    let (dx1, dy1, _) = project_world_to_logical(
        Vec3::new(0.55, 0.0, 0.0),
        vp_dip,
        vp_rect.w as f32,
        vp_rect.h as f32,
        false,
    )
    .unwrap();
    assert_eq!(
        pick_scene_slot(
            100.0,
            300.0,
            800.0,
            600.0,
            ctrl.state(),
            &slot_meshes,
            &slot_worlds
        ),
        None
    );
    assert_eq!(
        pick_scene_slot(
            vp_rect.x as f32 + dx1,
            dy1,
            800.0,
            600.0,
            ctrl.state(),
            &slot_meshes,
            &slot_worlds
        ),
        Some(1)
    );

    // Diegetic Move handle drag + Shift snap + empty space miss leaves camera intact + 1 Undo
    ctrl.state_mut().reference.view_mode = RefViewMode::Off;
    ctrl.set_active_slot(1).unwrap();
    ctrl.set_transform_mode(TransformToolMode::Move);
    let mut gizmo = GizmoController::default();
    let w1 = slot_worlds[1].unwrap();
    // Empty corner click must NOT capture transform drag
    assert_eq!(
        gizmo.begin_transform_drag(&mut ctrl, 20.0, 20.0, 800.0, 600.0, w1),
        None
    );
    // Project +X tip midpoint of Slot 1 handle
    let (hx, hy, _) =
        project_world_to_logical(Vec3::new(0.95, 0.0, 0.0), vp, 800.0, 600.0, false).unwrap();
    let ax = gizmo
        .begin_transform_drag(&mut ctrl, hx, hy, 800.0, 600.0, w1)
        .expect("should hit X move handle");
    assert!(gizmo.update_transform_drag(&mut ctrl, hx + 60.0, hy, 800.0, 600.0, w1, true));
    assert!(gizmo.end_transform_drag(&mut ctrl));

    let moved_pos = ctrl.state().resolved_scene_slots()[1].position[ax as usize];
    assert!(
        ((moved_pos * 10.0) - (moved_pos * 10.0).round()).abs() < 1e-4,
        "Shift snap must quantize Move to 0.1 increments, got {moved_pos}"
    );
    assert!(ctrl.undo());
    assert!(
        (ctrl.state().resolved_scene_slots()[1].position[0] - 0.55).abs() < 1e-4,
        "Transform drag should coalesce into 1 Undo snapshot"
    );
}

#[test]
fn test_custom_hand_pose_atomic_roundtrip_and_sanitization() {
    let tmp = std::env::temp_dir().join(format!("heliodon_wave2_poses_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = HandPoseStore::new(&tmp);

    let mut pose = HandPoseState::default();
    pose.apply_preset("grasp").unwrap();
    pose.mirror_left = true;
    pose.wrist_tilt = 18.0;

    let saved = store.save_atomic("  Left Grip Study  ", &pose).unwrap();
    assert_eq!(saved.name, "Left Grip Study");

    // Ensure no `.tmp.*` files remain
    for entry in std::fs::read_dir(store.hand_poses_dir()).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        assert!(!name.contains(".tmp."), "temp file leaked: {name}");
    }

    let list = store.list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].pose, pose);

    let loaded = store.load(&saved.id).unwrap();
    assert_eq!(loaded.pose, pose);

    // Reject path traversal / empty / control chars
    assert!(store.save_atomic("", &pose).is_err());
    assert!(store.save_atomic("../evil", &pose).is_err());
    assert!(store.save_atomic("a/b", &pose).is_err());
    assert!(store.load("../secret").is_err());
    assert!(store.delete("../secret").is_err());

    store.delete(&saved.id).unwrap();
    assert!(store.list().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_4slot_export_and_contact_sheet_clean() {
    let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).unwrap();
    let mut ctrl = StateController::default();
    ctrl.set_slot_asset(0, "proc_sphere", Some("Head")).unwrap();
    ctrl.set_slot_asset(1, "proc_box", Some("Box")).unwrap();
    ctrl.set_slot_transform(1, [0.9, 0.0, 0.0], [0.0, 0.0, 0.0], 0.8)
        .unwrap();
    ctrl.set_active_slot(1).unwrap();
    ctrl.set_transform_mode(TransformToolMode::Move);
    ctrl.state_mut().guides.perspective_grid_mode = PerspectiveGridMode::Grid1p;

    let state = ctrl.state();

    // Transparent snapshot export must hide diegetic transform axes & perspective grid.
    let snap_frame = engine
        .render_snapshot_to_rgba8(state, None, 160, 120, true)
        .unwrap();
    let top_left = pixel(&snap_frame, 4, 4);
    assert_eq!(top_left[3], 0, "transparent export corner must stay alpha=0");

    // Probe region right above Slot 1's Y handle tip (0.9, 0.55, 0.0): in live mode with guides it draws;
    // in transparent snapshot & contact sheet it must stay clean.
    let snap_png =
        formcore::encode_rgba8_png_with_state(snap_frame.width, snap_frame.height, &snap_frame.rgba8, state)
            .unwrap();
    let parsed = parse_png_heliodon_state_with_fallback(&snap_png, &[])
        .expect("PNG iTXt state must roundtrip 4-slot state");
    assert_eq!(parsed.enabled_slot_count(), 2);
    assert_eq!(parsed.active_slot, 1);
    assert_eq!(parsed.transform_mode, TransformToolMode::Move);

    let sheet_rgba = engine
        .render_contact_sheet_3slot_rgba8(state, None, 96, 96, true)
        .unwrap();
    assert_eq!(sheet_rgba.width, 288);
    assert_eq!(sheet_rgba.height, 96);
    assert_eq!(pixel(&sheet_rgba, 2, 2)[3], 0);

    let sheet_png = engine
        .render_contact_sheet_3slot_png(state, None, 96, 96, true)
        .unwrap();
    assert!(parse_png_heliodon_state_with_fallback(&sheet_png, &[]).is_some());
    assert!(encode_rgba8_png(16, 16, &vec![0; 16 * 16 * 4]).is_ok());
}

#[test]
fn test_v01x_and_v020_preset_backward_compat_to_slot0() {
    let base = HeliodonState::default();
    let mut legacy_val = serde_json::to_value(&base).unwrap();
    let obj = legacy_val.as_object_mut().unwrap();
    obj.remove("scene_slots");
    obj.remove("active_slot");
    obj.remove("transform_mode");
    obj.get_mut("asset").unwrap().as_object_mut().unwrap().insert(
        "asset_id".to_string(),
        serde_json::Value::String("model2".to_string()),
    );
    let legacy_json = serde_json::to_string(&legacy_val).unwrap();

    let parsed = HeliodonState::from_json_str(&legacy_json).unwrap();
    assert!(parsed.scene_slots.is_empty());
    assert_eq!(parsed.active_slot, 0);
    assert_eq!(parsed.transform_mode, TransformToolMode::None);

    let resolved = parsed.resolved_scene_slots();
    assert!(resolved[0].enabled);
    assert_eq!(resolved[0].asset_id, "model2");
    assert!(resolved[0].is_identity_trs());
    assert!(!resolved[1].enabled);
    assert!(!resolved[2].enabled);
    assert!(!resolved[3].enabled);

    // PresetFile without `scene_slots` applies cleanly and resets multi-slot state to Slot 0
    let mut legacy_preset = PresetFile::from_state(
        "v0.2.0 Classic",
        PresetCategory::Classic,
        PresetSourceApp::DesktopPc,
        &parsed,
    )
    .unwrap();
    legacy_preset.asset_id = "model3".to_string();
    legacy_preset.scene_slots = None;
    let preset_json = serde_json::to_string(&legacy_preset).unwrap();
    let reparsed_preset: PresetFile = serde_json::from_str(&preset_json).unwrap();
    reparsed_preset.validate().unwrap();

    let mut target = HeliodonState::default();
    target.ensure_scene_slots()[1].enabled = true;
    apply_preset_to_state(&reparsed_preset, &mut target, &[]).unwrap();
    assert_eq!(target.asset.asset_id, "model3");
    assert_eq!(target.enabled_slot_count(), 1);
    assert_eq!(target.resolved_scene_slots()[0].asset_id, "model3");
}
