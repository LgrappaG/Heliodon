//! 3D Loomis cranial guide ribbons & camera-accurate horizon / 1P-2P perspective grids.

use std::f32::consts::{FRAC_PI_4, TAU};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};

use crate::landmarks::landmarks_for_asset;
use crate::state::{
    spherical_to_dir, CameraState, HeliodonState, PerspectiveGridMode, ProjectionMode,
    TransformToolMode, MAX_SCENE_SLOTS,
};

const LOOMIS_COLOR_LINEAR: [f32; 3] = [0.76, 0.78, 0.82];
const GRID_COLOR_LINEAR: [f32; 3] = [0.68, 0.71, 0.76];
const HORIZON_COLOR_LINEAR: [f32; 3] = [0.78, 0.80, 0.84];

/// GPU vertex for screen-space expanded continuous 3D guide ribbons (`TriangleList`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct GuideVertex {
    pub pos_a: [f32; 3],
    pub pos_b: [f32; 3],
    /// `[end_t (0|1), side (-1|+1), half_width_px, alpha_base]`
    pub params: [f32; 4],
    /// `[r_lin, g_lin, b_lin, back_pass_alpha_ratio]`
    pub color_meta: [f32; 4],
}

impl GuideVertex {
    pub const ATTRIBS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x4,
        3 => Float32x4
    ];

    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBS,
        }
    }
}

/// Computes the camera horizon height in NDC Y `[-inf, +inf]` (`0.0` at level pitch or Ortho).
///
/// Positive `pitch_deg` (camera above looking down) places the horizon above center (`ndc_y > 0`).
pub fn compute_horizon_ndc_y(camera: &CameraState) -> f32 {
    if matches!(camera.projection, ProjectionMode::Ortho) {
        return 0.0;
    }
    let focal_mm = (camera.focal_length_mm as f32).clamp(16.0, 200.0);
    let fov_rad = 2.0 * (12.0 / focal_mm).atan();
    let tan_half = (0.5 * fov_rad).tan().max(1e-4);
    let pitch_rad = camera.pitch_deg.clamp(-89.0, 89.0).to_radians();
    let ndc_y = pitch_rad.tan() / tan_half;
    if ndc_y.is_finite() {
        ndc_y
    } else {
        0.0
    }
}

fn push_segment(
    out: &mut Vec<GuideVertex>,
    a: Vec3,
    b: Vec3,
    half_width_px: f32,
    alpha_base: f32,
    color_lin: [f32; 3],
    back_ratio: f32,
) {
    if !a.is_finite() || !b.is_finite() || (b - a).length_squared() < 1e-10 {
        return;
    }
    let pa = a.to_array();
    let pb = b.to_array();
    let cm = [color_lin[0], color_lin[1], color_lin[2], back_ratio];
    let v00 = GuideVertex {
        pos_a: pa,
        pos_b: pb,
        params: [0.0, -1.0, half_width_px, alpha_base],
        color_meta: cm,
    };
    let v01 = GuideVertex {
        pos_a: pa,
        pos_b: pb,
        params: [0.0, 1.0, half_width_px, alpha_base],
        color_meta: cm,
    };
    let v11 = GuideVertex {
        pos_a: pa,
        pos_b: pb,
        params: [1.0, 1.0, half_width_px, alpha_base],
        color_meta: cm,
    };
    let v10 = GuideVertex {
        pos_a: pa,
        pos_b: pb,
        params: [1.0, -1.0, half_width_px, alpha_base],
        color_meta: cm,
    };
    out.extend_from_slice(&[v00, v01, v11, v00, v11, v10]);
}

fn push_polyline(
    out: &mut Vec<GuideVertex>,
    pts: &[Vec3],
    closed: bool,
    half_width_px: f32,
    alpha_base: f32,
    color_lin: [f32; 3],
    back_ratio: f32,
) {
    if pts.len() < 2 {
        return;
    }
    for w in pts.windows(2) {
        push_segment(out, w[0], w[1], half_width_px, alpha_base, color_lin, back_ratio);
    }
    if closed {
        push_segment(
            out,
            pts[pts.len() - 1],
            pts[0],
            half_width_px,
            alpha_base,
            color_lin,
            back_ratio,
        );
    }
}

fn append_loomis_guides(
    out: &mut Vec<GuideVertex>,
    state: &HeliodonState,
    slot_worlds: &[Option<Mat4>; MAX_SCENE_SLOTS],
) {
    let slots = state.resolved_scene_slots();
    let active_idx = (state.active_slot as usize).min(MAX_SCENE_SLOTS - 1);
    let chosen_slot = if slots[active_idx].enabled
        && landmarks_for_asset(&slots[active_idx].asset_id).is_some()
    {
        Some(active_idx)
    } else {
        slots
            .iter()
            .position(|s| s.enabled && !s.asset_id.is_empty() && landmarks_for_asset(&s.asset_id).is_some())
    };
    let Some(slot_idx) = chosen_slot else {
        return;
    };
    let Some(lm) = landmarks_for_asset(&slots[slot_idx].asset_id) else {
        return;
    };

    let slot_world = slot_worlds[slot_idx].unwrap_or_else(|| {
        if state.scene_slots.is_empty() {
            state.turntable_matrix()
        } else {
            state.turntable_matrix() * slots[slot_idx].local_trs_matrix()
        }
    });

    let offset_y = state.guides.loomis_offset_y.clamp(-0.5, 0.5);
    let scale = state.guides.loomis_scale.clamp(0.5, 1.6);
    let center = Vec3::new(
        lm.cranium_center_xyz[0],
        lm.cranium_center_xyz[1] + offset_y,
        lm.cranium_center_xyz[2],
    );
    let facing_rot = Quat::from_rotation_y(lm.facing_yaw_deg.to_radians());
    let to_world = |local_offset: Vec3| -> Vec3 {
        slot_world.transform_point3(center + facing_rot * local_offset)
    };
    let r = (lm.sphere_radius_ratio * scale).max(0.05);
    let r_ring = r * 1.03;
    let ax_x = lm.center_axis_offset[0];
    let ax_z = lm.center_axis_offset[1];

    let y_brow_off = lm.brow_ratio * r;
    let y_nose_off = lm.nose_ratio * r;
    let y_chin_off = lm.chin_ratio * r;

    let half_w = 0.65_f32;
    let alpha = 0.70_f32;
    let back_ratio = 0.15 / 0.70;

    // 1. Brow / eye-line equatorial ring (XZ plane at y_brow)
    let mut brow_ring = Vec::with_capacity(48);
    for i in 0..48 {
        let th = (i as f32 / 48.0) * TAU;
        brow_ring.push(to_world(Vec3::new(
            ax_x + th.sin() * r_ring,
            y_brow_off,
            ax_z + th.cos() * r_ring,
        )));
    }
    push_polyline(
        out,
        &brow_ring,
        true,
        half_w,
        alpha,
        LOOMIS_COLOR_LINEAR,
        back_ratio,
    );

    // 2. Central sagittal meridian ring around cranial ball (YZ plane at x = ax_x)
    let mut meridian_ring = Vec::with_capacity(48);
    for i in 0..48 {
        let th = (i as f32 / 48.0) * TAU;
        meridian_ring.push(to_world(Vec3::new(
            ax_x,
            th.cos() * r_ring,
            ax_z + th.sin() * r_ring,
        )));
    }
    push_polyline(
        out,
        &meridian_ring,
        true,
        half_w,
        alpha,
        LOOMIS_COLOR_LINEAR,
        back_ratio,
    );

    // 3. Front vertical facial centerline descending from brow -> nose -> chin
    let front_line = [
        to_world(Vec3::new(ax_x, y_brow_off, ax_z + r_ring)),
        to_world(Vec3::new(ax_x, y_nose_off, ax_z + r * 1.07)),
        to_world(Vec3::new(ax_x, y_chin_off, ax_z + r * 0.96)),
    ];
    push_polyline(
        out,
        &front_line,
        false,
        half_w,
        alpha,
        LOOMIS_COLOR_LINEAR,
        back_ratio,
    );

    // 4. Left & right temporal/parietal cut ovals + horizontal/vertical Loomis crossbars
    let side_x_off = r * 0.82;
    let side_r = r * 0.62;
    for sign in [-1.0_f32, 1.0_f32] {
        let sx_off = ax_x + sign * side_x_off;
        let mut side_oval = Vec::with_capacity(36);
        for i in 0..36 {
            let th = (i as f32 / 36.0) * TAU;
            side_oval.push(to_world(Vec3::new(
                sx_off,
                y_brow_off + th.cos() * side_r,
                ax_z + th.sin() * side_r,
            )));
        }
        push_polyline(
            out,
            &side_oval,
            true,
            half_w,
            alpha,
            LOOMIS_COLOR_LINEAR,
            back_ratio,
        );

        // Crossbars inside the side cut oval
        let h0 = to_world(Vec3::new(sx_off, y_brow_off, ax_z - side_r));
        let h1 = to_world(Vec3::new(sx_off, y_brow_off, ax_z + side_r));
        push_segment(out, h0, h1, half_w * 0.88, alpha * 0.85, LOOMIS_COLOR_LINEAR, back_ratio);

        let v0 = to_world(Vec3::new(sx_off, y_brow_off - side_r, ax_z));
        let v1 = to_world(Vec3::new(sx_off, y_brow_off + side_r, ax_z));
        push_segment(out, v0, v1, half_w * 0.88, alpha * 0.85, LOOMIS_COLOR_LINEAR, back_ratio);
    }

    // 5. Hairline, nose-base, and chin front horizontal proportion arcs
    let mut emit_front_arc = |y_off: f32, rad: f32, span_rad: f32, segs: usize, a_mul: f32| {
        let mut arc = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let ang = (t * 2.0 - 1.0) * span_rad;
            arc.push(to_world(Vec3::new(
                ax_x + ang.sin() * rad,
                y_off,
                ax_z + ang.cos() * rad,
            )));
        }
        push_polyline(
            out,
            &arc,
            false,
            half_w * 0.90,
            alpha * a_mul,
            LOOMIS_COLOR_LINEAR,
            back_ratio,
        );
    };

    emit_front_arc(0.65 * r, r_ring * 0.78, 0.78, 12, 0.85);
    emit_front_arc(y_nose_off, r * 1.08, 0.62, 12, 0.90);
    emit_front_arc(y_chin_off, r * 0.96, 0.38, 8, 0.95);
}

fn append_perspective_grid(out: &mut Vec<GuideVertex>, state: &HeliodonState) {
    let mode = state.guides.perspective_grid_mode;
    if mode == PerspectiveGridMode::Off {
        return;
    }
    let opacity = state.guides.grid_opacity.clamp(0.0, 1.0);
    if opacity <= 0.001 {
        return;
    }

    let cam = &state.camera;
    let target = Vec3::from_array(cam.target);
    let cam_dir = spherical_to_dir(cam.yaw_deg, cam.pitch_deg);
    let eye = target + cam_dir * cam.distance;

    // 1. Horizon line (all active modes: Horizon, Grid1p, Grid2p)
    let horiz_alpha = (opacity * 1.15).clamp(0.0, 0.95);
    if matches!(cam.projection, ProjectionMode::Ortho) {
        let up_ref = if cam_dir.y.abs() > 0.96 { Vec3::Z } else { Vec3::Y };
        let forward = -cam_dir;
        let right = forward.cross(up_ref).normalize_or_zero();
        let center = target + forward * 15.0;
        let segs = 8;
        let mut pts = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            pts.push(center + right * ((t * 2.0 - 1.0) * 18.0));
        }
        push_polyline(out, &pts, false, 0.60, horiz_alpha, HORIZON_COLOR_LINEAR, 0.25);
    } else {
        let mut horiz_fwd = Vec3::new(-cam_dir.x, 0.0, -cam_dir.z);
        if horiz_fwd.length_squared() < 1e-6 {
            horiz_fwd = Vec3::NEG_Z;
        } else {
            horiz_fwd = horiz_fwd.normalize();
        }
        let horiz_right = horiz_fwd.cross(Vec3::Y).normalize_or_zero();
        let center = Vec3::new(eye.x, eye.y, eye.z) + horiz_fwd * 32.0;
        let segs = 8;
        let mut pts = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            pts.push(center + horiz_right * ((t * 2.0 - 1.0) * 60.0));
        }
        push_polyline(out, &pts, false, 0.60, horiz_alpha, HORIZON_COLOR_LINEAR, 0.25);
    }

    if mode == PerspectiveGridMode::Horizon {
        return;
    }

    // 2. Ground perspective grid on y = -0.502 (matching procedural ground plane)
    let ground_y = -0.502_f32;
    let angle = if mode == PerspectiveGridMode::Grid2p {
        FRAC_PI_4
    } else {
        0.0
    };
    let dir_u = Vec3::new(angle.cos(), 0.0, angle.sin());
    let dir_v = Vec3::new(-angle.sin(), 0.0, angle.cos());

    let lines_half = 8_i32;
    let spacing = 0.35_f32;
    let extent = lines_half as f32 * spacing;
    let segs = 8_usize;

    let fade_at = |p: Vec3| -> f32 {
        let r = p.x.hypot(p.z);
        let t = ((r - 0.9) / (extent - 0.9).max(0.1)).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        1.0 - smooth * 0.88
    };

    for i in -lines_half..=lines_half {
        let off = i as f32 * spacing;
        let is_major = i == 0;
        let hw = if is_major { 0.62 } else { 0.50 };
        let base_a = opacity * if is_major { 1.0 } else { 0.72 };

        for s in 0..segs {
            let t0 = ((s as f32 / segs as f32) * 2.0 - 1.0) * extent;
            let t1 = (((s + 1) as f32 / segs as f32) * 2.0 - 1.0) * extent;

            let p0 = Vec3::new(0.0, ground_y, 0.0) + dir_u * off + dir_v * t0;
            let p1 = Vec3::new(0.0, ground_y, 0.0) + dir_u * off + dir_v * t1;
            let fade_u = 0.5 * (fade_at(p0) + fade_at(p1));
            push_segment(out, p0, p1, hw, base_a * fade_u, GRID_COLOR_LINEAR, 0.20);

            let q0 = Vec3::new(0.0, ground_y, 0.0) + dir_v * off + dir_u * t0;
            let q1 = Vec3::new(0.0, ground_y, 0.0) + dir_v * off + dir_u * t1;
            let fade_v = 0.5 * (fade_at(q0) + fade_at(q1));
            push_segment(out, q0, q1, hw, base_a * fade_v, GRID_COLOR_LINEAR, 0.20);
        }
    }
}

fn append_diegetic_transform_gizmo(
    out: &mut Vec<GuideVertex>,
    state: &HeliodonState,
    slot_worlds: &[Option<Mat4>; MAX_SCENE_SLOTS],
    active_axis: Option<u8>,
) {
    if state.transform_mode == TransformToolMode::None {
        return;
    }
    let slots = state.resolved_scene_slots();
    let idx = (state.active_slot as usize).min(MAX_SCENE_SLOTS - 1);
    if !slots[idx].enabled {
        return;
    }
    let world = slot_worlds[idx]
        .unwrap_or_else(|| state.turntable_matrix() * slots[idx].local_trs_matrix());
    let center = world.w_axis.truncate();
    if !center.is_finite() {
        return;
    }
    let axis_len = 0.62_f32;
    let ring_r = 0.56_f32;
    let axis_colors: [[f32; 3]; 3] = [
        [0.82, 0.24, 0.24],
        [0.24, 0.76, 0.36],
        [0.23, 0.56, 0.78],
    ];
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];

    for (ax_i, (&ax, &col)) in axes.iter().zip(axis_colors.iter()).enumerate() {
        let is_hot = active_axis == Some(ax_i as u8);
        let hw = if is_hot { 1.35 } else { 0.85 };
        let alpha = if is_hot { 0.96 } else { 0.78 };
        let back_r = 0.28;

        match state.transform_mode {
            TransformToolMode::None => {}
            TransformToolMode::Move => {
                let tip = center + ax * axis_len;
                push_segment(out, center, tip, hw, alpha, col, back_r);
                let perp1 = if ax.x.abs() > 0.8 { Vec3::Y } else { Vec3::X };
                let perp2 = ax.cross(perp1).normalize_or_zero();
                let p1 = ax.cross(perp2).normalize_or_zero();
                let base_pt = tip - ax * 0.085;
                for dir in [p1, -p1, perp2, -perp2] {
                    push_segment(out, tip, base_pt + dir * 0.036, hw * 0.95, alpha, col, back_r);
                }
            }
            TransformToolMode::Rotate => {
                let u = if ax.x.abs() > 0.8 { Vec3::Y } else { Vec3::X };
                let v = ax.cross(u).normalize_or_zero();
                let u = v.cross(ax).normalize_or_zero();
                let mut ring = Vec::with_capacity(48);
                for s in 0..48 {
                    let th = (s as f32 / 48.0) * TAU;
                    ring.push(center + (u * th.cos() + v * th.sin()) * ring_r);
                }
                push_polyline(out, &ring, true, hw, alpha, col, back_r);
            }
            TransformToolMode::Scale => {
                let tip = center + ax * axis_len;
                push_segment(out, center, tip, hw, alpha, col, back_r);
                let u = if ax.x.abs() > 0.8 { Vec3::Y } else { Vec3::X };
                let v = ax.cross(u).normalize_or_zero();
                let u = v.cross(ax).normalize_or_zero();
                let d = 0.034_f32;
                let sq = [
                    tip + u * d + v * d,
                    tip - u * d + v * d,
                    tip - u * d - v * d,
                    tip + u * d - v * d,
                ];
                push_polyline(out, &sq, true, hw, alpha, col, back_r);
            }
        }
    }
}

/// Builds active 3D Loomis guides, perspective/horizon grids, and diegetic `T/R/S` transform handles.
pub fn build_guide_vertices_with_slots(
    state: &HeliodonState,
    slot_worlds: &[Option<Mat4>; MAX_SCENE_SLOTS],
    active_transform_axis: Option<u8>,
) -> Vec<GuideVertex> {
    let mut out = Vec::new();
    if state.guides.loomis_guides_enabled {
        append_loomis_guides(&mut out, state, slot_worlds);
    }
    if state.guides.perspective_grid_mode != PerspectiveGridMode::Off {
        append_perspective_grid(&mut out, state);
    }
    if state.transform_mode != TransformToolMode::None {
        append_diegetic_transform_gizmo(&mut out, state, slot_worlds, active_transform_axis);
    }
    out
}

/// Builds all active 3D Loomis cranial ribbons and perspective/horizon grid segments.
pub fn build_guide_vertices(state: &HeliodonState) -> Vec<GuideVertex> {
    let empty: [Option<Mat4>; MAX_SCENE_SLOTS] = [None; MAX_SCENE_SLOTS];
    build_guide_vertices_with_slots(state, &empty, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizon_ndc_y_is_finite_and_monotonic() {
        let mut cam = HeliodonState::default().camera;
        cam.projection = ProjectionMode::Perspective;
        cam.focal_length_mm = 50;

        cam.pitch_deg = 0.0;
        let y0 = compute_horizon_ndc_y(&cam);
        assert!(y0.abs() < 1e-6);

        cam.pitch_deg = 30.0;
        let y_pos = compute_horizon_ndc_y(&cam);
        assert!(y_pos.is_finite() && y_pos > 1.0);

        cam.pitch_deg = -30.0;
        let y_neg = compute_horizon_ndc_y(&cam);
        assert!(y_neg.is_finite() && (y_neg + y_pos).abs() < 1e-5);

        cam.projection = ProjectionMode::Ortho;
        cam.pitch_deg = 45.0;
        assert_eq!(compute_horizon_ndc_y(&cam), 0.0);
    }

    #[test]
    fn build_guide_vertices_respects_head_vs_non_head_and_grids() {
        let mut st = HeliodonState::default();
        assert!(build_guide_vertices(&st).is_empty());

        st.guides.loomis_guides_enabled = true;
        st.asset.asset_id = "model1".to_string();
        assert!(!build_guide_vertices(&st).is_empty());

        st.asset.asset_id = "hand_right".to_string();
        assert!(build_guide_vertices(&st).is_empty());

        st.asset.asset_id = "proc_box".to_string();
        assert!(build_guide_vertices(&st).is_empty());

        st.guides.perspective_grid_mode = PerspectiveGridMode::Grid2p;
        assert!(!build_guide_vertices(&st).is_empty());
    }
}
