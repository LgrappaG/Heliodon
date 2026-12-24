//! Diegetic 3D Light Gizmo Controller & Arcball / Place-Highlight Raycaster.
//!
//! Zero dashed orbit rings, zero leader lines, zero permanent viewport labels.
//! Provides:
//! - 4-state 120ms cubic-out opacity lifecycle (`0%/12%` outside -> `32%` idle -> `100%` hover -> clean drag)
//! - Gimbal-lock-free camera-aligned spherical arcball orbit (`Shift` 15° snap)
//! - `Ctrl+Alt+Drag` surface-normal "Place Highlight" mesh raycasting
//! - HiDPI & `Flip H`-aware logical coordinate hit-testing (works on occluded back lights too)

use glam::{EulerRot, Mat4, Quat, Vec3, Vec4};

use crate::mesh::FormMesh;
use crate::state::{
    spherical_to_dir, viewport_3d_rect, HeliodonState, StateController, TransformToolMode,
    MAX_SCENE_SLOTS,
};
use crate::uniforms::{
    GizmoLightGpu, GizmoUniforms, GIZMO_STATE_DRAGGING, GIZMO_STATE_HOVERED, GIZMO_STATE_MUTED,
    GIZMO_STATE_SELECTED, GIZMO_STATE_SHOW_GAUGE, GIZMO_STATE_SOLO, MAX_LIGHTS,
};

pub const GIZMO_ORBIT_RADIUS: f32 = 1.08;
const GIZMO_HIT_RADIUS_PX: f32 = 24.0;
const TRANSFORM_HIT_RADIUS_PX: f32 = 14.0;
const FADE_DURATION_MS: f32 = 120.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TransformAxis {
    X = 0,
    Y = 1,
    Z = 2,
}

impl TransformAxis {
    pub fn unit_vec(self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::Y => Vec3::Y,
            Self::Z => Vec3::Z,
        }
    }
}

/// Computes camera-adaptive gizmo orbit radius so orbs never clip off-screen at 85mm/135mm
/// while staying outside the normalized 0.5-radius subject sphere.
pub fn effective_orbit_radius(state: &HeliodonState) -> f32 {
    let focal_mm = (state.camera.focal_length_mm as f32).clamp(16.0, 200.0);
    let fov_rad = 2.0 * (12.0 / focal_mm).atan();
    let frustum_half_h = state.camera.distance * (0.5 * fov_rad).tan();
    (frustum_half_h * 0.85).clamp(0.64, 1.05)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragMode {
    Orb,
    AltOrbit,
    PlaceHighlight,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GizmoHoverInfo {
    pub hovered_light_idx: i32,
    pub selected_light_idx: i32,
    pub dragging_light_idx: i32,
    pub kind: u32,
    pub kelvin: u32,
    pub intensity_pct: u32,
    pub screen_x: f32,
    pub screen_y: f32,
    pub occluded: bool,
    pub visible: bool,
}

#[derive(Debug, Clone)]
struct BvhNode {
    min: [f32; 3],
    max: [f32; 3],
    /// When `tri_count > 0`, leaf spanning `tri_indices[first_or_left .. first_or_left + tri_count]`.
    /// When `tri_count == 0`, internal node with children `first_or_left` and `first_or_left + 1`.
    first_or_left: u32,
    tri_count: u32,
}

#[derive(Debug, Clone)]
struct MeshBvh {
    asset_id: String,
    vert_count: usize,
    index_count: usize,
    nodes: Vec<BvhNode>,
    tri_starts: Vec<u32>,
}

impl MeshBvh {
    fn build(mesh: &FormMesh) -> Self {
        let tri_total = mesh.indices.len() / 3;
        let mut tri_starts: Vec<u32> = (0..tri_total as u32).map(|t| t * 3).collect();
        let mut tri_centroids: Vec<Vec3> = Vec::with_capacity(tri_total);
        for t in 0..tri_total {
            let b = t * 3;
            let (Some(v0), Some(v1), Some(v2)) = (
                mesh.vertices.get(mesh.indices[b] as usize),
                mesh.vertices.get(mesh.indices[b + 1] as usize),
                mesh.vertices.get(mesh.indices[b + 2] as usize),
            ) else {
                tri_centroids.push(Vec3::ZERO);
                continue;
            };
            let c = (Vec3::from_array(v0.position)
                + Vec3::from_array(v1.position)
                + Vec3::from_array(v2.position))
                * (1.0 / 3.0);
            tri_centroids.push(c);
        }

        let mut nodes = Vec::with_capacity((tri_total / 4).max(16));
        if !tri_starts.is_empty() {
            nodes.push(BvhNode {
                min: [0.0; 3],
                max: [0.0; 3],
                first_or_left: 0,
                tri_count: tri_starts.len() as u32,
            });
            Self::subdivide(0, 0, tri_starts.len(), mesh, &tri_centroids, &mut tri_starts, &mut nodes);
        }
        Self {
            asset_id: mesh.asset_id.clone(),
            vert_count: mesh.vertices.len(),
            index_count: mesh.indices.len(),
            nodes,
            tri_starts,
        }
    }

    fn bounds_of(
        slice: &[u32],
        mesh: &FormMesh,
    ) -> ([f32; 3], [f32; 3]) {
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        for &idx_start in slice {
            let b = idx_start as usize;
            for k in 0..3 {
                if let Some(v) = mesh.vertices.get(mesh.indices[b + k] as usize) {
                    let p = Vec3::from_array(v.position);
                    bmin = bmin.min(p);
                    bmax = bmax.max(p);
                }
            }
        }
        (bmin.to_array(), bmax.to_array())
    }

    fn subdivide(
        node_idx: usize,
        start: usize,
        end: usize,
        mesh: &FormMesh,
        centroids: &[Vec3],
        tri_starts: &mut [u32],
        nodes: &mut Vec<BvhNode>,
    ) {
        let count = end - start;
        let (bmin, bmax) = Self::bounds_of(&tri_starts[start..end], mesh);
        nodes[node_idx].min = bmin;
        nodes[node_idx].max = bmax;

        if count <= 8 {
            nodes[node_idx].first_or_left = start as u32;
            nodes[node_idx].tri_count = count as u32;
            return;
        }

        let ext = Vec3::from_array(bmax) - Vec3::from_array(bmin);
        let axis = if ext.x >= ext.y && ext.x >= ext.z {
            0
        } else if ext.y >= ext.z {
            1
        } else {
            2
        };

        let mid = start + count / 2;
        tri_starts[start..end].select_nth_unstable_by(mid - start, |&a, &b| {
            let ca = centroids[(a / 3) as usize][axis];
            let cb = centroids[(b / 3) as usize][axis];
            ca.total_cmp(&cb)
        });

        let left_idx = nodes.len();
        nodes.push(BvhNode {
            min: [0.0; 3],
            max: [0.0; 3],
            first_or_left: 0,
            tri_count: 0,
        });
        nodes.push(BvhNode {
            min: [0.0; 3],
            max: [0.0; 3],
            first_or_left: 0,
            tri_count: 0,
        });
        nodes[node_idx].first_or_left = left_idx as u32;
        nodes[node_idx].tri_count = 0;

        Self::subdivide(left_idx, start, mid, mesh, centroids, tri_starts, nodes);
        Self::subdivide(left_idx + 1, mid, end, mesh, centroids, tri_starts, nodes);
    }

    #[inline]
    fn ray_aabb_t(orig: Vec3, inv_dir: Vec3, bmin: [f32; 3], bmax: [f32; 3], max_t: f32) -> Option<f32> {
        let mut tmin = 0.0_f32;
        let mut tmax = max_t;
        for a in 0..3 {
            let t1 = (bmin[a] - orig[a]) * inv_dir[a];
            let t2 = (bmax[a] - orig[a]) * inv_dir[a];
            let lo = t1.min(t2);
            let hi = t1.max(t2);
            tmin = tmin.max(lo);
            tmax = tmax.min(hi);
            if tmax < tmin {
                return None;
            }
        }
        Some(tmin)
    }

    fn raycast(&self, mesh: &FormMesh, orig: Vec3, dir: Vec3) -> Option<(f32, Vec3)> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv_dir = Vec3::new(
            if dir.x.abs() > 1e-8 { 1.0 / dir.x } else { 1e8_f32.copysign(dir.x) },
            if dir.y.abs() > 1e-8 { 1.0 / dir.y } else { 1e8_f32.copysign(dir.y) },
            if dir.z.abs() > 1e-8 { 1.0 / dir.z } else { 1e8_f32.copysign(dir.z) },
        );

        let mut best_t = f32::INFINITY;
        let mut best_n = Vec3::Y;
        let mut hit = false;

        let mut stack = [0usize; 64];
        let mut sp = 0usize;
        if Self::ray_aabb_t(orig, inv_dir, self.nodes[0].min, self.nodes[0].max, best_t).is_some() {
            stack[0] = 0;
            sp = 1;
        }

        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp]];
            if node.tri_count > 0 {
                let start = node.first_or_left as usize;
                let end = start + node.tri_count as usize;
                for &idx_start in &self.tri_starts[start..end] {
                    let b = idx_start as usize;
                    let (Some(vert0), Some(vert1), Some(vert2)) = (
                        mesh.vertices.get(mesh.indices[b] as usize),
                        mesh.vertices.get(mesh.indices[b + 1] as usize),
                        mesh.vertices.get(mesh.indices[b + 2] as usize),
                    ) else {
                        continue;
                    };
                    let v0 = Vec3::from_array(vert0.position);
                    let v1 = Vec3::from_array(vert1.position);
                    let v2 = Vec3::from_array(vert2.position);
                    if let Some((t, face_n)) = ray_triangle_intersect(orig, dir, v0, v1, v2) {
                        if t < best_t {
                            let avg_n = (Vec3::from_array(vert0.normal)
                                + Vec3::from_array(vert1.normal)
                                + Vec3::from_array(vert2.normal))
                            .normalize_or_zero();
                            best_t = t;
                            best_n = if avg_n.length_squared() > 1e-6 { avg_n } else { face_n };
                            hit = true;
                        }
                    }
                }
            } else {
                let left = node.first_or_left as usize;
                let right = left + 1;
                let tl = Self::ray_aabb_t(orig, inv_dir, self.nodes[left].min, self.nodes[left].max, best_t);
                let tr = Self::ray_aabb_t(orig, inv_dir, self.nodes[right].min, self.nodes[right].max, best_t);
                match (tl, tr) {
                    (Some(dl), Some(dr)) if sp + 2 <= stack.len() => {
                        if dl < dr {
                            stack[sp] = right;
                            stack[sp + 1] = left;
                        } else {
                            stack[sp] = left;
                            stack[sp + 1] = right;
                        }
                        sp += 2;
                    }
                    (Some(_), _) if sp < stack.len() => {
                        stack[sp] = left;
                        sp += 1;
                    }
                    (_, Some(_)) if sp < stack.len() => {
                        stack[sp] = right;
                        sp += 1;
                    }
                    _ => {}
                }
            }
        }
        hit.then_some((best_t, best_n))
    }
}

#[derive(Debug, Clone)]
pub struct GizmoController {
    pub cursor_inside: bool,
    pub hovered_idx: Option<usize>,
    pub selected_idx: usize,
    pub dragging_idx: Option<usize>,
    drag_mode: Option<DragMode>,
    drag_back_hemisphere: bool,
    drag_raw_az_el: Option<(f32, f32)>,
    last_pointer_logical: Option<(f32, f32)>,
    drag_raw_dir: Option<Vec3>,
    scroll_gauge_ms: f32,
    opacities: [f32; MAX_LIGHTS],
    target_opacities: [f32; MAX_LIGHTS],
    anim_elapsed_ms: f32,
    animating: bool,
    cached_bvh: Option<MeshBvh>,
    transform_dragging_axis: Option<TransformAxis>,
    transform_drag_start_px: Option<(f32, f32)>,
    transform_drag_start_pos: [f32; 3],
    transform_drag_start_rot: [f32; 3],
    transform_drag_start_scale: f32,
}

impl Default for GizmoController {
    fn default() -> Self {
        Self {
            cursor_inside: true,
            hovered_idx: None,
            selected_idx: 0,
            dragging_idx: None,
            drag_mode: None,
            drag_back_hemisphere: false,
            drag_raw_az_el: None,
            last_pointer_logical: None,
            drag_raw_dir: None,
            scroll_gauge_ms: 0.0,
            opacities: [0.85; MAX_LIGHTS],
            target_opacities: [0.85; MAX_LIGHTS],
            anim_elapsed_ms: FADE_DURATION_MS,
            animating: false,
            cached_bvh: None,
            transform_dragging_axis: None,
            transform_drag_start_px: None,
            transform_drag_start_pos: [0.0; 3],
            transform_drag_start_rot: [0.0; 3],
            transform_drag_start_scale: 1.0,
        }
    }
}

/// Converts a unit light direction vector back to `(azimuth_deg, elevation_deg)`.
pub fn dir_to_spherical(dir: Vec3, fallback_azimuth_deg: f32) -> (f32, f32) {
    let n = dir.normalize_or_zero();
    if n.length_squared() < 1e-8 {
        return (fallback_azimuth_deg, 0.0);
    }
    let el = n.y.clamp(-1.0, 1.0).asin().to_degrees().clamp(-90.0, 90.0);
    let horiz_sq = n.x * n.x + n.z * n.z;
    let az = if horiz_sq > 1e-6 {
        n.x.atan2(n.z).to_degrees().clamp(-180.0, 180.0)
    } else {
        fallback_azimuth_deg
    };
    (az, el)
}

/// Computes camera `(right, up, cam_dir)` orthonormal basis matching `StateController::build_camera_uniforms`.
pub fn camera_basis(cam_yaw_deg: f32, cam_pitch_deg: f32) -> (Vec3, Vec3, Vec3) {
    let cam_dir = spherical_to_dir(cam_yaw_deg, cam_pitch_deg);
    let up_ref = if cam_dir.y.abs() > 0.96 { Vec3::Z } else { Vec3::Y };
    let forward = -cam_dir;
    let right = forward.cross(up_ref).normalize_or_zero();
    let up = right.cross(forward).normalize_or_zero();
    (right, up, cam_dir)
}

/// Rotates a unit light vector across a camera-aligned virtual sphere without polar gimbal lock.
pub fn arcball_rotate_dir(
    current_dir: Vec3,
    cam_yaw_deg: f32,
    cam_pitch_deg: f32,
    dx_norm: f32,
    dy_norm: f32,
    flip_h: bool,
) -> Vec3 {
    let (right, up, _) = camera_basis(cam_yaw_deg, cam_pitch_deg);
    let signed_dx = if flip_h { -dx_norm } else { dx_norm };
    let yaw_q = Quat::from_axis_angle(up, signed_dx * std::f32::consts::PI);
    let pitch_q = Quat::from_axis_angle(right, dy_norm * std::f32::consts::PI);
    (yaw_q * pitch_q * current_dir).normalize_or_zero()
}

/// Projects a world point into logical viewport coordinates `(x_logical, y_logical, ndc_z)`, honoring `flip_h`.
pub fn project_world_to_logical(
    world_pos: Vec3,
    view_proj: Mat4,
    view_w: f32,
    view_h: f32,
    flip_h: bool,
) -> Option<(f32, f32, f32)> {
    let clip = view_proj * world_pos.extend(1.0);
    if clip.w <= 1e-4 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    let mut u = ndc.x * 0.5 + 0.5;
    let v = 0.5 - ndc.y * 0.5;
    if flip_h {
        u = 1.0 - u;
    }
    Some((u * view_w, v * view_h, ndc.z))
}

fn ray_from_logical(
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
    flip_h: bool,
    inv_view_proj: Mat4,
) -> (Vec3, Vec3) {
    let w = view_w.max(1.0);
    let h = view_h.max(1.0);
    let mut u = (x_logical / w).clamp(0.0, 1.0);
    let v = (y_logical / h).clamp(0.0, 1.0);
    if flip_h {
        u = 1.0 - u;
    }
    let ndc_x = u * 2.0 - 1.0;
    let ndc_y = 1.0 - v * 2.0;

    let p_near = inv_view_proj * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
    let p_far = inv_view_proj * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
    let near_w = if p_near.w.abs() > 1e-6 {
        p_near.truncate() / p_near.w
    } else {
        p_near.truncate()
    };
    let far_w = if p_far.w.abs() > 1e-6 {
        p_far.truncate() / p_far.w
    } else {
        p_far.truncate()
    };
    (near_w, (far_w - near_w).normalize_or_zero())
}

fn ray_triangle_intersect(
    orig: Vec3,
    dir: Vec3,
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
) -> Option<(f32, Vec3)> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det.abs() < 1e-7 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = orig - v0;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(qvec) * inv_det;
    if t <= 1e-4 {
        return None;
    }
    let face_n = e1.cross(e2).normalize_or_zero();
    Some((t, face_n))
}

fn ray_sphere_intersect(orig: Vec3, dir: Vec3, radius: f32) -> Option<(f32, Vec3)> {
    let b = orig.dot(dir);
    let c = orig.length_squared() - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    let t_hit = if t > 1e-4 { t } else { -b + disc.sqrt() };
    if t_hit <= 1e-4 {
        return None;
    }
    let hit = orig + dir * t_hit;
    Some((t_hit, hit.normalize_or_zero()))
}

fn dist_point_to_segment_2d(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let abx = b[0] - a[0];
    let aby = b[1] - a[1];
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-6 {
        return (p[0] - a[0]).hypot(p[1] - a[1]);
    }
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / len_sq).clamp(0.0, 1.0);
    let qx = a[0] + abx * t;
    let qy = a[1] + aby * t;
    (p[0] - qx).hypot(p[1] - qy)
}

/// Raycasts active 4-slot scene meshes in logical viewport coordinates (`Diptych` + `Flip H` aware)
/// and returns the closest hit slot index `0..=3`.
pub fn pick_scene_slot(
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
    state: &HeliodonState,
    slot_meshes: &[Option<&FormMesh>; MAX_SCENE_SLOTS],
    slot_worlds: &[Option<Mat4>; MAX_SCENE_SLOTS],
) -> Option<u8> {
    if view_w <= 1.0 || view_h <= 1.0 {
        return None;
    }
    let vp_3d = viewport_3d_rect(
        view_w.round().max(1.0) as u32,
        view_h.round().max(1.0) as u32,
        state.reference.view_mode,
        state.reference.split_pos,
    );
    if x_logical < vp_3d.x as f32 || x_logical > (vp_3d.x + vp_3d.w) as f32 {
        return None;
    }
    let local_x = x_logical - vp_3d.x as f32;
    let local_y = y_logical - vp_3d.y as f32;
    let cam_u = StateController::build_camera_uniforms_from(state, vp_3d.w, vp_3d.h, 1.0);
    let inv_vp = Mat4::from_cols_array_2d(&cam_u.inv_view_proj);
    let (ray_orig, ray_dir) = ray_from_logical(
        local_x,
        local_y,
        vp_3d.w as f32,
        vp_3d.h as f32,
        state.camera.flip_h,
        inv_vp,
    );

    let slots = state.resolved_scene_slots();
    let mut best: Option<(u8, f32)> = None;
    for i in 0..MAX_SCENE_SLOTS {
        if !slots[i].enabled {
            continue;
        }
        let Some(world) = slot_worlds[i] else {
            continue;
        };
        if world.determinant().abs() < 1e-8 {
            continue;
        }
        let inv_world = world.inverse();
        let local_orig = inv_world.transform_point3(ray_orig);
        let local_dir_raw = inv_world.transform_vector3(ray_dir);
        let dir_scale = local_dir_raw.length();
        if dir_scale <= 1e-6 {
            continue;
        }
        let local_dir = local_dir_raw / dir_scale;

        if ray_sphere_intersect(local_orig, local_dir, 0.62).is_none() {
            continue;
        }
        let local_t = if let Some(mesh) = slot_meshes[i] {
            let bvh = MeshBvh::build(mesh);
            bvh.raycast(mesh, local_orig, local_dir).map(|(t, _)| t)
        } else {
            ray_sphere_intersect(local_orig, local_dir, 0.50).map(|(t, _)| t)
        };
        if let Some(t_loc) = local_t {
            let world_t = t_loc / dir_scale;
            if world_t.is_finite() && best.is_none_or(|(_, bt)| world_t < bt) {
                best = Some((i as u8, world_t));
            }
        }
    }
    best.map(|(idx, _)| idx)
}

impl GizmoController {
    fn compute_targets(&mut self, state: &HeliodonState) {
        let count = state.lighting.lights.len().min(MAX_LIGHTS);
        let mut changed = false;
        for (i, next) in self.target_opacities.iter_mut().enumerate() {
            let target = if i >= count || !state.ui.gizmos_visible {
                0.0
            } else if let Some(drag_i) = self.dragging_idx {
                if i == drag_i {
                    0.96
                } else {
                    0.14
                }
            } else if let Some(hov_i) = self.hovered_idx {
                if i == hov_i {
                    1.0
                } else {
                    0.18
                }
            } else if !self.cursor_inside {
                if state.ui.gizmos_auto_hide {
                    0.0
                } else {
                    0.82
                }
            } else if state.lighting.lights[i].muted || !state.lighting.lights[i].enabled {
                0.28
            } else if i == self.selected_idx {
                0.92
            } else {
                0.78
            };
            if (*next - target).abs() > 1e-4 {
                *next = target;
                changed = true;
            }
        }
        if changed {
            self.anim_elapsed_ms = 0.0;
            self.animating = true;
        }
    }

    pub fn is_animating(&self) -> bool {
        self.animating || self.scroll_gauge_ms > 0.0
    }

    /// Advances the 120ms cubic-out fade transitions. Returns `true` ONLY while animating.
    pub fn tick_fade(&mut self, state: &HeliodonState, dt_ms: f32) -> bool {
        self.compute_targets(state);
        if self.scroll_gauge_ms > 0.0 {
            self.scroll_gauge_ms = (self.scroll_gauge_ms - dt_ms.max(0.0)).max(0.0);
        }
        if self.animating {
            self.anim_elapsed_ms = (self.anim_elapsed_ms + dt_ms.max(0.0)).min(FADE_DURATION_MS);
            let t = (self.anim_elapsed_ms / FADE_DURATION_MS).clamp(0.0, 1.0);
            let inv = 1.0 - t;
            let ease = 1.0 - inv * inv * inv;
            let mut max_diff = 0.0_f32;
            for i in 0..MAX_LIGHTS {
                let cur = self.opacities[i];
                let tgt = self.target_opacities[i];
                let next = cur + (tgt - cur) * ease;
                self.opacities[i] = if t >= 1.0 { tgt } else { next };
                max_diff = max_diff.max((tgt - self.opacities[i]).abs());
            }
            if t >= 1.0 || max_diff < 0.002 {
                self.opacities = self.target_opacities;
                self.animating = false;
            }
        }
        self.is_animating()
    }

    /// Snap opacities immediately (used for deterministic tests or non-animated renders).
    pub fn sync_immediate(&mut self, state: &HeliodonState) {
        self.compute_targets(state);
        self.opacities = self.target_opacities;
        self.anim_elapsed_ms = FADE_DURATION_MS;
        self.animating = false;
    }

    /// Returns projected `(idx, x_logical, y_logical, ndc_z)` for all active lights using the real 3D camera.
    pub fn projected_gizmo_points(
        &self,
        state: &HeliodonState,
        view_w: f32,
        view_h: f32,
    ) -> Vec<(usize, f32, f32, f32)> {
        if !state.ui.gizmos_visible || view_w <= 1.0 || view_h <= 1.0 {
            return Vec::new();
        }
        let vp_3d = viewport_3d_rect(
            view_w.round().max(1.0) as u32,
            view_h.round().max(1.0) as u32,
            state.reference.view_mode,
            state.reference.split_pos,
        );
        let rx = vp_3d.x as f32;
        let ry = vp_3d.y as f32;
        let rw = vp_3d.w as f32;
        let rh = vp_3d.h as f32;
        let cam_u = StateController::build_camera_uniforms_from(state, vp_3d.w, vp_3d.h, 1.0);
        let view_proj = Mat4::from_cols_array_2d(&cam_u.view_proj);
        let orbit_r = effective_orbit_radius(state);

        let mut pts = Vec::with_capacity(MAX_LIGHTS);
        for (i, l) in state.lighting.lights.iter().take(MAX_LIGHTS).enumerate() {
            let world_pos = spherical_to_dir(l.azimuth_deg, l.elevation_deg) * orbit_r;
            if let Some((sx, sy, depth)) = project_world_to_logical(
                world_pos,
                view_proj,
                rw,
                rh,
                state.camera.flip_h,
            ) {
                pts.push((i, rx + sx, ry + sy, depth));
            }
        }
        pts
    }

    /// Hit-tests light glyphs in logical viewport pixels (`Flip H`-aware, front & back lights clickable).
    pub fn hit_test_light(
        &self,
        state: &HeliodonState,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
    ) -> Option<usize> {
        let vp_3d = viewport_3d_rect(
            view_w.round().max(1.0) as u32,
            view_h.round().max(1.0) as u32,
            state.reference.view_mode,
            state.reference.split_pos,
        );
        if x_logical < vp_3d.x as f32 || x_logical > (vp_3d.x + vp_3d.w) as f32 {
            return None;
        }
        let mut best: Option<(usize, f32)> = None;
        for (i, sx, sy, depth) in self.projected_gizmo_points(state, view_w, view_h) {
            let dist = (x_logical - sx).hypot(y_logical - sy);
            if dist <= GIZMO_HIT_RADIUS_PX {
                let score = dist + depth * 2.0;
                if best.is_none_or(|(_, b)| score < b) {
                    best = Some((i, score));
                }
            }
        }
        best.map(|(i, _)| i)
    }

    /// Maps logical cursor coordinates 1:1 onto the projected virtual orbit sphere, wrapping smoothly onto the back hemisphere past the rim.
    fn direct_sphere_drag_dir(
        state: &HeliodonState,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        started_back: bool,
    ) -> Option<Vec3> {
        if view_w <= 1.0 || view_h <= 1.0 {
            return None;
        }
        let vp_3d = viewport_3d_rect(
            view_w.round().max(1.0) as u32,
            view_h.round().max(1.0) as u32,
            state.reference.view_mode,
            state.reference.split_pos,
        );
        let local_x = x_logical - vp_3d.x as f32;
        let local_y = y_logical - vp_3d.y as f32;
        let rw = vp_3d.w as f32;
        let rh = vp_3d.h as f32;
        let orbit_r = effective_orbit_radius(state);
        let (right, up, cam_dir) = camera_basis(state.camera.yaw_deg, state.camera.pitch_deg);
        let cam_u = StateController::build_camera_uniforms_from(state, vp_3d.w, vp_3d.h, 1.0);
        let view_proj = Mat4::from_cols_array_2d(&cam_u.view_proj);
        let flip_h = state.camera.flip_h;

        let (cx, cy, _) = project_world_to_logical(Vec3::ZERO, view_proj, rw, rh, flip_h)?;
        let (rx, ry, _) =
            project_world_to_logical(right * orbit_r, view_proj, rw, rh, flip_h)?;
        let (ux, uy, _) =
            project_world_to_logical(up * orbit_r, view_proj, rw, rh, flip_h)?;
        let r_px = ((rx - cx).hypot(ry - cy) + (ux - cx).hypot(uy - cy)) * 0.5;
        if r_px < 8.0 {
            return None;
        }

        let raw_nx = (local_x - cx) / r_px;
        let nx = if flip_h { -raw_nx } else { raw_nx };
        let ny = -(local_y - cy) / r_px;
        let rr = nx.hypot(ny);
        let (u, v) = if rr > 1e-5 { (nx / rr, ny / rr) } else { (1.0, 0.0) };

        let theta = if !started_back {
            if rr <= 1.0 {
                rr.asin()
            } else {
                (std::f32::consts::FRAC_PI_2 + (rr - 1.0) * std::f32::consts::FRAC_PI_2)
                    .min(std::f32::consts::PI - 0.04)
            }
        } else if rr <= 1.0 {
            std::f32::consts::PI - rr.asin()
        } else {
            (std::f32::consts::FRAC_PI_2 - (rr - 1.0) * std::f32::consts::FRAC_PI_2).max(0.04)
        };

        let sin_t = theta.sin();
        let cos_t = theta.cos();
        Some(((right * u + up * v) * sin_t + cam_dir * cos_t).normalize_or_zero())
    }

    /// Handles pointer move: updates hover state or drags active light via hybrid 1:1 sphere / Alt+Drag turntable / Place Highlight.
    #[allow(clippy::too_many_arguments)]
    pub fn pointer_move(
        &mut self,
        controller: &mut StateController,
        mesh: &FormMesh,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        shift_held: bool,
        alt_held: bool,
        ctrl_held: bool,
    ) -> bool {
        let was_inside = self.cursor_inside;
        self.cursor_inside = true;

        if let Some(drag_i) = self.dragging_idx {
            let mode = self.drag_mode.unwrap_or(DragMode::Orb);
            if mode == DragMode::PlaceHighlight || (ctrl_held && alt_held) {
                let hit = self.place_highlight_on_mesh(
                    controller,
                    mesh,
                    x_logical,
                    y_logical,
                    view_w,
                    view_h,
                    drag_i,
                );
                self.last_pointer_logical = Some((x_logical, y_logical));
                return hit;
            }

            let Some((lx, ly)) = self.last_pointer_logical else {
                self.last_pointer_logical = Some((x_logical, y_logical));
                return false;
            };
            let dx = x_logical - lx;
            let dy = y_logical - ly;
            self.last_pointer_logical = Some((x_logical, y_logical));
            if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
                return false;
            }

            let fallback_az = controller
                .state()
                .lighting
                .lights
                .get(drag_i)
                .map(|l| l.azimuth_deg)
                .unwrap_or(0.0);

            let (mut raw_az, mut raw_el) = if mode == DragMode::AltOrbit {
                let min_dim = view_w.min(view_h).max(64.0);
                let signed_dx = if controller.state().camera.flip_h {
                    -dx / min_dim
                } else {
                    dx / min_dim
                };
                let dy_norm = dy / min_dim;
                let (cur_az, cur_el) = self.drag_raw_az_el.unwrap_or_else(|| {
                    controller
                        .state()
                        .lighting
                        .lights
                        .get(drag_i)
                        .map(|l| (l.azimuth_deg, l.elevation_deg))
                        .unwrap_or((0.0, 30.0))
                });
                let mut next_az = cur_az + signed_dx * 240.0;
                while next_az > 180.0 {
                    next_az -= 360.0;
                }
                while next_az < -180.0 {
                    next_az += 360.0;
                }
                let next_el = (cur_el - dy_norm * 180.0).clamp(-85.0, 85.0);
                (next_az, next_el)
            } else {
                let next_dir = Self::direct_sphere_drag_dir(
                    controller.state(),
                    x_logical,
                    y_logical,
                    view_w,
                    view_h,
                    self.drag_back_hemisphere,
                )
                .unwrap_or_else(|| {
                    let min_dim = view_w.min(view_h).max(64.0);
                    let cur_dir = self.drag_raw_dir.unwrap_or(Vec3::Z);
                    arcball_rotate_dir(
                        cur_dir,
                        controller.state().camera.yaw_deg,
                        controller.state().camera.pitch_deg,
                        dx / min_dim,
                        dy / min_dim,
                        controller.state().camera.flip_h,
                    )
                });
                self.drag_raw_dir = Some(next_dir);
                dir_to_spherical(next_dir, fallback_az)
            };

            self.drag_raw_az_el = Some((raw_az, raw_el));
            if shift_held {
                raw_az = (raw_az / 15.0).round() * 15.0;
                if raw_az > 180.0 {
                    raw_az -= 360.0;
                }
                raw_el = (raw_el / 15.0).round() * 15.0;
            }
            if let Some(light) = controller.state_mut().lighting.lights.get_mut(drag_i) {
                light.azimuth_deg = raw_az.clamp(-180.0, 180.0);
                light.elevation_deg = raw_el.clamp(-90.0, 90.0);
            }
            controller.state_mut().lighting.active_preset_id = None;
            return true;
        }

        let prev_hover = self.hovered_idx;
        let next_hover = self.hit_test_light(controller.state(), x_logical, y_logical, view_w, view_h);
        self.hovered_idx = next_hover;
        if prev_hover != next_hover || !was_inside {
            self.compute_targets(controller.state());
            return true;
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pointer_down(
        &mut self,
        controller: &mut StateController,
        mesh: &FormMesh,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        button: u32,
        _shift_held: bool,
        alt_held: bool,
        ctrl_held: bool,
    ) -> Option<usize> {
        self.cursor_inside = true;
        self.last_pointer_logical = Some((x_logical, y_logical));
        let light_count = controller.state().lighting.lights.len();
        if light_count == 0 {
            return None;
        }

        if button == 0 && ctrl_held && alt_held {
            let idx = self.selected_idx.min(light_count - 1);
            controller.begin_gesture();
            self.dragging_idx = Some(idx);
            self.drag_mode = Some(DragMode::PlaceHighlight);
            self.drag_back_hemisphere = false;
            self.selected_idx = idx;
            self.place_highlight_on_mesh(
                controller, mesh, x_logical, y_logical, view_w, view_h, idx,
            );
            self.compute_targets(controller.state());
            return Some(idx);
        }

        if button == 0 && alt_held {
            let idx = self.selected_idx.min(light_count - 1);
            controller.begin_gesture();
            self.dragging_idx = Some(idx);
            self.drag_mode = Some(DragMode::AltOrbit);
            self.drag_back_hemisphere = false;
            self.selected_idx = idx;
            if let Some(l) = controller.state().lighting.lights.get(idx) {
                self.drag_raw_az_el = Some((l.azimuth_deg, l.elevation_deg));
                self.drag_raw_dir = Some(spherical_to_dir(l.azimuth_deg, l.elevation_deg));
            }
            self.compute_targets(controller.state());
            return Some(idx);
        }

        if let Some(hit_idx) = self.hit_test_light(controller.state(), x_logical, y_logical, view_w, view_h)
        {
            self.selected_idx = hit_idx;
            self.hovered_idx = Some(hit_idx);
            if button == 0 {
                controller.begin_gesture();
                self.dragging_idx = Some(hit_idx);
                self.drag_mode = Some(DragMode::Orb);
                if let Some(l) = controller.state().lighting.lights.get(hit_idx) {
                    let dir = spherical_to_dir(l.azimuth_deg, l.elevation_deg);
                    let (_, _, cam_dir) = camera_basis(
                        controller.state().camera.yaw_deg,
                        controller.state().camera.pitch_deg,
                    );
                    self.drag_back_hemisphere = dir.dot(cam_dir) < -0.05;
                    self.drag_raw_dir = Some(dir);
                    self.drag_raw_az_el = Some((l.azimuth_deg, l.elevation_deg));
                }
            }
            self.compute_targets(controller.state());
            return Some(hit_idx);
        }
        None
    }

    pub fn pointer_up(&mut self, controller: &mut StateController) -> bool {
        let was_dragging = self.dragging_idx.is_some();
        self.dragging_idx = None;
        self.drag_mode = None;
        self.drag_back_hemisphere = false;
        self.drag_raw_az_el = None;
        self.drag_raw_dir = None;
        self.last_pointer_logical = None;
        if was_dragging {
            controller.commit_gesture();
        }
        self.compute_targets(controller.state());
        was_dragging
    }

    pub fn pointer_enter(&mut self, state: &HeliodonState) -> bool {
        if self.cursor_inside {
            return false;
        }
        self.cursor_inside = true;
        self.compute_targets(state);
        true
    }

    pub fn pointer_leave(&mut self, state: &HeliodonState) -> bool {
        if !self.cursor_inside && self.hovered_idx.is_none() {
            return false;
        }
        self.cursor_inside = false;
        self.hovered_idx = None;
        self.compute_targets(state);
        true
    }

    pub fn scroll_intensity(&mut self, controller: &mut StateController, delta_steps: f32) -> bool {
        let Some(idx) = self.dragging_idx.or(self.hovered_idx) else {
            return false;
        };
        let Some(light) = controller.state_mut().lighting.lights.get_mut(idx) else {
            return false;
        };
        light.intensity = (light.intensity + delta_steps * 0.15).clamp(0.0, 20.0);
        self.scroll_gauge_ms = 650.0;
        true
    }

    /// Raycasts mesh under `(x_logical, y_logical)` and aims light `light_idx` so the highlight lands under cursor.
    #[allow(clippy::too_many_arguments)]
    pub fn place_highlight_on_mesh(
        &mut self,
        controller: &mut StateController,
        mesh: &FormMesh,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        light_idx: usize,
    ) -> bool {
        if view_w <= 1.0 || view_h <= 1.0 {
            return false;
        }
        let vp_3d = viewport_3d_rect(
            view_w.round().max(1.0) as u32,
            view_h.round().max(1.0) as u32,
            controller.state().reference.view_mode,
            controller.state().reference.split_pos,
        );
        if x_logical < vp_3d.x as f32 || x_logical > (vp_3d.x + vp_3d.w) as f32 {
            return false;
        }
        let local_x = x_logical - vp_3d.x as f32;
        let local_y = y_logical - vp_3d.y as f32;
        let cam_u = StateController::build_camera_uniforms_from(
            controller.state(),
            vp_3d.w,
            vp_3d.h,
            1.0,
        );
        let inv_vp = Mat4::from_cols_array_2d(&cam_u.inv_view_proj);
        let cam_pos = Vec3::new(
            cam_u.camera_pos_fov[0],
            cam_u.camera_pos_fov[1],
            cam_u.camera_pos_fov[2],
        );
        let (ray_orig, ray_dir) = ray_from_logical(
            local_x,
            local_y,
            vp_3d.w as f32,
            vp_3d.h as f32,
            controller.state().camera.flip_h,
            inv_vp,
        );

        let tt = &controller.state().asset.turntable_deg;
        let model_rot = Quat::from_euler(
            EulerRot::YXZ,
            tt.yaw.to_radians(),
            tt.pitch.to_radians(),
            tt.roll.to_radians(),
        );
        let inv_rot = model_rot.inverse();
        let local_orig = inv_rot * ray_orig;
        let local_dir = (inv_rot * ray_dir).normalize_or_zero();

        let bvh_matches = self.cached_bvh.as_ref().is_some_and(|b| {
            b.asset_id == mesh.asset_id
                && b.vert_count == mesh.vertices.len()
                && b.index_count == mesh.indices.len()
        });
        if !bvh_matches {
            self.cached_bvh = Some(MeshBvh::build(mesh));
        }

        let mut best_hit = if ray_sphere_intersect(local_orig, local_dir, 0.95).is_some() {
            self.cached_bvh
                .as_ref()
                .and_then(|bvh| bvh.raycast(mesh, local_orig, local_dir))
        } else {
            None
        };

        if best_hit.is_none() {
            best_hit = ray_sphere_intersect(local_orig, local_dir, 0.5);
        }

        let Some((t, local_n)) = best_hit else {
            return false;
        };
        let hit_pos = ray_orig + ray_dir * t;
        let world_n = (model_rot * local_n).normalize_or_zero();
        let v_to_cam = (cam_pos - hit_pos).normalize_or_zero();
        let refl = (-v_to_cam) - 2.0 * (-v_to_cam).dot(world_n) * world_n;
        let aim_light_dir = (refl * 0.85 + world_n * 0.15).normalize_or_zero();

        let fallback_az = controller
            .state()
            .lighting
            .lights
            .get(light_idx)
            .map(|l| l.azimuth_deg)
            .unwrap_or(0.0);
        let (az, el) = dir_to_spherical(aim_light_dir, fallback_az);
        if let Some(light) = controller.state_mut().lighting.lights.get_mut(light_idx) {
            light.azimuth_deg = az;
            light.elevation_deg = el;
        }
        controller.state_mut().lighting.active_preset_id = None;
        self.drag_raw_dir = Some(aim_light_dir);
        true
    }

    pub fn build_gizmo_uniforms(&self, state: &HeliodonState, pass_mode: u32) -> GizmoUniforms {
        let mut out = GizmoUniforms::default();
        if !state.ui.gizmos_visible {
            return out;
        }
        let count = state.lighting.lights.len().min(MAX_LIGHTS);
        let orbit_r = effective_orbit_radius(state);
        out.gizmo_meta = [count as u32, pass_mode, 0, 0];

        for (i, l) in state.lighting.lights.iter().take(MAX_LIGHTS).enumerate() {
            let dir = spherical_to_dir(l.azimuth_deg, l.elevation_deg);
            let world_pos = dir * orbit_r;
            let rgb = l.resolved_linear_rgb();
            let mut flags = 0_u32;
            if i == self.selected_idx {
                flags |= GIZMO_STATE_SELECTED;
            }
            if self.hovered_idx == Some(i) {
                flags |= GIZMO_STATE_HOVERED;
            }
            if self.dragging_idx == Some(i) {
                flags |= GIZMO_STATE_DRAGGING;
                if self.scroll_gauge_ms > 0.0 {
                    flags |= GIZMO_STATE_SHOW_GAUGE;
                }
            }
            if l.muted || !l.enabled {
                flags |= GIZMO_STATE_MUTED;
            }
            if l.solo {
                flags |= GIZMO_STATE_SOLO;
            }

            let base_radius = if self.hovered_idx == Some(i) || self.dragging_idx == Some(i) {
                0.088
            } else {
                0.072
            };
            let radius = if pass_mode == 1 {
                base_radius * 0.88
            } else {
                base_radius
            };
            let base_op = self.opacities[i];
            let alpha = if pass_mode == 1 { base_op * 0.42 } else { base_op };
            let aim = (-dir).normalize_or_zero();
            out.gizmos[i] = GizmoLightGpu {
                world_pos_radius: [world_pos.x, world_pos.y, world_pos.z, radius],
                color_alpha: [rgb[0], rgb[1], rgb[2], alpha],
                aim_dir_intensity: [aim.x, aim.y, aim.z, (l.intensity / 6.0).clamp(0.0, 1.0)],
                kind_state: [l.kind.gpu_code(), flags, 0, 0],
            };
        }
        out
    }

    pub fn hover_info(
        &self,
        state: &HeliodonState,
        view_w: f32,
        view_h: f32,
        mesh_depth_probe: impl Fn(Vec3) -> bool,
    ) -> GizmoHoverInfo {
        let mut info = GizmoHoverInfo {
            hovered_light_idx: self.hovered_idx.map(|i| i as i32).unwrap_or(-1),
            selected_light_idx: self.selected_idx as i32,
            dragging_light_idx: self.dragging_idx.map(|i| i as i32).unwrap_or(-1),
            visible: state.ui.gizmos_visible,
            ..Default::default()
        };
        let target_idx = self.dragging_idx.or(self.hovered_idx);
        let Some(idx) = target_idx else {
            return info;
        };
        let Some(light) = state.lighting.lights.get(idx) else {
            return info;
        };
        info.kind = light.kind.gpu_code();
        info.kelvin = light.kelvin;
        info.intensity_pct = (light.intensity * 50.0).round().max(0.0) as u32;

        let vp_3d = viewport_3d_rect(
            view_w.max(1.0).round() as u32,
            view_h.max(1.0).round() as u32,
            state.reference.view_mode,
            state.reference.split_pos,
        );
        let cam_u = StateController::build_camera_uniforms_from(
            state,
            vp_3d.w,
            vp_3d.h,
            1.0,
        );
        let view_proj = Mat4::from_cols_array_2d(&cam_u.view_proj);
        let orbit_r = effective_orbit_radius(state);
        let world_pos = spherical_to_dir(light.azimuth_deg, light.elevation_deg) * orbit_r;
        if let Some((sx, sy, _)) = project_world_to_logical(
            world_pos,
            view_proj,
            vp_3d.w as f32,
            vp_3d.h as f32,
            state.camera.flip_h,
        ) {
            info.screen_x = vp_3d.x as f32 + sx;
            info.screen_y = vp_3d.y as f32 + sy;
        }
        info.occluded = mesh_depth_probe(world_pos);
        info
    }

    pub fn active_transform_axis(&self) -> Option<TransformAxis> {
        self.transform_dragging_axis
    }

    /// Hit-tests the diegetic `Move / Rotate / Scale` axis handles for the active slot.
    /// Returns `None` on empty viewport space so normal pointer dragging stays Camera Orbit.
    #[allow(clippy::too_many_arguments)]
    pub fn begin_transform_drag(
        &mut self,
        controller: &mut StateController,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        slot_world: Mat4,
    ) -> Option<TransformAxis> {
        let mode = controller.state().transform_mode;
        if mode == TransformToolMode::None || view_w <= 1.0 || view_h <= 1.0 {
            return None;
        }
        let vp_3d = viewport_3d_rect(
            view_w.round().max(1.0) as u32,
            view_h.round().max(1.0) as u32,
            controller.state().reference.view_mode,
            controller.state().reference.split_pos,
        );
        if x_logical < vp_3d.x as f32 || x_logical > (vp_3d.x + vp_3d.w) as f32 {
            return None;
        }
        let cam_u = StateController::build_camera_uniforms_from(
            controller.state(),
            vp_3d.w,
            vp_3d.h,
            1.0,
        );
        let vp = Mat4::from_cols_array_2d(&cam_u.view_proj);
        let flip_h = controller.state().camera.flip_h;
        let rx = vp_3d.x as f32;
        let ry = vp_3d.y as f32;
        let rw = vp_3d.w as f32;
        let rh = vp_3d.h as f32;

        let center = slot_world.w_axis.truncate();
        let mut best: Option<(TransformAxis, f32)> = None;
        let axes = [TransformAxis::X, TransformAxis::Y, TransformAxis::Z];

        match mode {
            TransformToolMode::None => return None,
            TransformToolMode::Move | TransformToolMode::Scale => {
                let (cx, cy, _) = project_world_to_logical(center, vp, rw, rh, flip_h)?;
                for ax in axes {
                    let tip = center + ax.unit_vec() * 0.62;
                    if let Some((tx, ty, _)) = project_world_to_logical(tip, vp, rw, rh, flip_h) {
                        let d = dist_point_to_segment_2d(
                            [x_logical, y_logical],
                            [rx + cx, ry + cy],
                            [rx + tx, ry + ty],
                        );
                        if d <= TRANSFORM_HIT_RADIUS_PX && best.is_none_or(|(_, bd)| d < bd) {
                            best = Some((ax, d));
                        }
                    }
                }
            }
            TransformToolMode::Rotate => {
                let ring_r = 0.56_f32;
                let segs = 48_usize;
                for ax in axes {
                    let n = ax.unit_vec();
                    let u = if n.x.abs() > 0.8 { Vec3::Y } else { Vec3::X };
                    let v = n.cross(u).normalize_or_zero();
                    let u = v.cross(n).normalize_or_zero();
                    let mut pts = Vec::with_capacity(segs + 1);
                    for s in 0..=segs {
                        let th = (s as f32 / segs as f32) * std::f32::consts::TAU;
                        let wp = center + (u * th.cos() + v * th.sin()) * ring_r;
                        if let Some((sx, sy, _)) = project_world_to_logical(wp, vp, rw, rh, flip_h) {
                            pts.push([rx + sx, ry + sy]);
                        }
                    }
                    for w in pts.windows(2) {
                        let d = dist_point_to_segment_2d([x_logical, y_logical], w[0], w[1]);
                        if d <= TRANSFORM_HIT_RADIUS_PX && best.is_none_or(|(_, bd)| d < bd) {
                            best = Some((ax, d));
                        }
                    }
                }
            }
        }

        let (axis, _) = best?;
        let active_idx = (controller.state().active_slot as usize).min(MAX_SCENE_SLOTS - 1);
        let slots = controller.state().resolved_scene_slots();
        controller.begin_gesture();
        self.transform_dragging_axis = Some(axis);
        self.transform_drag_start_px = Some((x_logical, y_logical));
        self.transform_drag_start_pos = slots[active_idx].position;
        self.transform_drag_start_rot = slots[active_idx].rotation_deg;
        self.transform_drag_start_scale = slots[active_idx].scale;
        Some(axis)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_transform_drag(
        &mut self,
        controller: &mut StateController,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        slot_world: Mat4,
        shift_held: bool,
    ) -> bool {
        let Some(axis) = self.transform_dragging_axis else {
            return false;
        };
        let Some((sx0, sy0)) = self.transform_drag_start_px else {
            return false;
        };
        let mode = controller.state().transform_mode;
        if mode == TransformToolMode::None || view_w <= 1.0 || view_h <= 1.0 {
            return false;
        }
        let vp_3d = viewport_3d_rect(
            view_w.round().max(1.0) as u32,
            view_h.round().max(1.0) as u32,
            controller.state().reference.view_mode,
            controller.state().reference.split_pos,
        );
        let cam_u = StateController::build_camera_uniforms_from(
            controller.state(),
            vp_3d.w,
            vp_3d.h,
            1.0,
        );
        let vp = Mat4::from_cols_array_2d(&cam_u.view_proj);
        let flip_h = controller.state().camera.flip_h;
        let rw = vp_3d.w as f32;
        let rh = vp_3d.h as f32;

        let center = slot_world.w_axis.truncate();
        let Some((cx, cy, _)) = project_world_to_logical(center, vp, rw, rh, flip_h) else {
            return false;
        };
        let ax_v = axis.unit_vec();
        let Some((tx, ty, _)) = project_world_to_logical(center + ax_v * 0.62, vp, rw, rh, flip_h)
        else {
            return false;
        };

        let dx = x_logical - sx0;
        let dy = y_logical - sy0;
        let dir_px = [tx - cx, ty - cy];
        let dir_len = dir_px[0].hypot(dir_px[1]);
        let signed_units = if dir_len > 4.0 {
            (dx * dir_px[0] + dy * dir_px[1]) / dir_len
        } else {
            dx - dy
        };

        let active_idx = (controller.state().active_slot as usize).min(MAX_SCENE_SLOTS - 1);
        let ax_idx = axis as usize;
        let scale_norm = (vp_3d.h as f32 * 0.25).max(32.0);
        let slots = controller.state_mut().ensure_scene_slots();
        let slot = &mut slots[active_idx];

        match mode {
            TransformToolMode::None => return false,
            TransformToolMode::Move => {
                let mut delta = signed_units / scale_norm;
                if shift_held {
                    delta = (delta * 10.0).round() / 10.0;
                }
                let mut next = self.transform_drag_start_pos[ax_idx] + delta;
                if shift_held {
                    next = (next * 10.0).round() / 10.0;
                }
                slot.position[ax_idx] = next.clamp(-20.0, 20.0);
            }
            TransformToolMode::Rotate => {
                let tang_px = [-dir_px[1], dir_px[0]];
                let tang_len = tang_px[0].hypot(tang_px[1]);
                let rot_px = if tang_len > 4.0 {
                    (dx * tang_px[0] + dy * tang_px[1]) / tang_len
                } else {
                    dx
                };
                let mut next = self.transform_drag_start_rot[ax_idx] + rot_px * 0.6;
                if shift_held {
                    next = (next / 15.0).round() * 15.0;
                }
                slot.rotation_deg[ax_idx] = next.clamp(-360.0, 360.0);
            }
            TransformToolMode::Scale => {
                let mut next = self.transform_drag_start_scale + signed_units / scale_norm;
                if shift_held {
                    next = (next * 10.0).round() / 10.0;
                }
                slot.scale = next.clamp(0.1, 4.0);
            }
        }
        true
    }

    pub fn end_transform_drag(&mut self, controller: &mut StateController) -> bool {
        let was = self.transform_dragging_axis.is_some();
        self.transform_dragging_axis = None;
        self.transform_drag_start_px = None;
        if was {
            controller.commit_gesture();
        }
        was
    }

    #[allow(clippy::too_many_arguments)]
    pub fn begin_transform_drag_in_slots(
        &mut self,
        controller: &mut StateController,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        slot_worlds: &[Option<Mat4>; MAX_SCENE_SLOTS],
    ) -> Option<TransformAxis> {
        let active_idx = (controller.state().active_slot as usize).min(MAX_SCENE_SLOTS - 1);
        let active_world = slot_worlds[active_idx].unwrap_or(Mat4::IDENTITY);
        self.begin_transform_drag(controller, x_logical, y_logical, view_w, view_h, active_world)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_transform_drag_in_slots(
        &mut self,
        controller: &mut StateController,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        slot_worlds: &[Option<Mat4>; MAX_SCENE_SLOTS],
        shift_held: bool,
    ) -> bool {
        let active_idx = (controller.state().active_slot as usize).min(MAX_SCENE_SLOTS - 1);
        let active_world = slot_worlds[active_idx].unwrap_or(Mat4::IDENTITY);
        self.update_transform_drag(
            controller,
            x_logical,
            y_logical,
            view_w,
            view_h,
            active_world,
            shift_held,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::procedural::generate_procedural;

    #[test]
    fn test_gizmo_arcball_no_gimbal_lock_and_flip_h_hittest() {
        let mut state = HeliodonState::default();
        // Start key light near North pole (+80 deg) and sweep straight across the pole via arcball.
        state.lighting.lights[0].azimuth_deg = 0.0;
        state.lighting.lights[0].elevation_deg = 80.0;

        let mut dir = spherical_to_dir(0.0, 80.0);
        let mut prev_dir = dir;
        let mut crossed_over = false;
        for _ in 0..16 {
            dir = arcball_rotate_dir(dir, 0.0, 0.0, 0.0, -0.04, false);
            assert!(
                dir.dot(prev_dir) > 0.96,
                "Arcball polar crossing caused sudden jump! dot={}",
                dir.dot(prev_dir)
            );
            if dir.z < -0.05 {
                crossed_over = true;
            }
            prev_dir = dir;
        }
        assert!(crossed_over, "Arcball should sweep cleanly past North pole to back side");

        // Flip H hit-testing check: light at +45 deg projects to right half normally, left half when Flip H is ON.
        let ctrl = GizmoController {
            cursor_inside: true,
            ..Default::default()
        };
        state.lighting.lights[0].azimuth_deg = 45.0;
        state.lighting.lights[0].elevation_deg = 15.0;
        let cam_ctrl = StateController::new(state.clone());
        let cam_u = cam_ctrl.build_camera_uniforms(800, 600, 1.0);
        let vp = Mat4::from_cols_array_2d(&cam_u.view_proj);
        let world_p = spherical_to_dir(45.0, 15.0) * effective_orbit_radius(&state);

        let (norm_x, norm_y, _) = project_world_to_logical(world_p, vp, 800.0, 600.0, false).unwrap();
        assert!(norm_x > 420.0);
        assert_eq!(ctrl.hit_test_light(&state, norm_x, norm_y, 800.0, 600.0), Some(0));

        state.camera.flip_h = true;
        assert_eq!(ctrl.hit_test_light(&state, norm_x, norm_y, 800.0, 600.0), None);
        assert_eq!(
            ctrl.hit_test_light(&state, 800.0 - norm_x, norm_y, 800.0, 600.0),
            Some(0)
        );
    }

    #[test]
    fn test_place_highlight_surface_normal_aiming() {
        let sphere = generate_procedural("proc_sphere").unwrap();
        let mut sc = StateController::default();
        let mut gizmo = GizmoController::default();

        // Click on the right-upper quadrant of the centered sphere (400, 300 center -> 455, 255).
        let hit = gizmo.place_highlight_on_mesh(&mut sc, &sphere, 455.0, 255.0, 800.0, 600.0, 0);
        assert!(hit, "Sphere surface raycast should hit front-right face");

        let key = &sc.state().lighting.lights[0];
        assert!(
            key.azimuth_deg > 10.0 && key.elevation_deg > 5.0,
            "Place Highlight on upper-right sphere face must aim Key Light right & up: az={}, el={}",
            key.azimuth_deg,
            key.elevation_deg
        );
    }

    #[test]
    fn test_always_visible_orbit_radius_and_hybrid_drag() {
        let state = HeliodonState::default();
        assert!(!state.ui.gizmos_auto_hide);
        let orbit_r = effective_orbit_radius(&state);
        assert!((0.64..=1.05).contains(&orbit_r));

        let mut gizmo = GizmoController::default();
        gizmo.pointer_leave(&state);
        gizmo.sync_immediate(&state);
        let u = gizmo.build_gizmo_uniforms(&state, 0);
        assert!(
            u.gizmos[0].color_alpha[3] > 0.7,
            "Gizmo must remain clearly visible on pointer leave when gizmos_auto_hide is false"
        );

        let sphere = generate_procedural("proc_sphere").unwrap();
        let mut sc = StateController::new(state.clone());
        let extra = sc.state().lighting.lights[0].clone();
        sc.state_mut().lighting.lights.push(extra);
        gizmo.selected_idx = 1;
        // Alt+Drag must rotate selected light (index 1), not force index 0.
        let hit = gizmo.pointer_down(&mut sc, &sphere, 400.0, 300.0, 800.0, 600.0, 0, false, true, false);
        assert_eq!(hit, Some(1));
        assert!(gizmo.pointer_move(&mut sc, &sphere, 460.0, 280.0, 800.0, 600.0, false, true, false));
        assert!((sc.state().lighting.lights[1].azimuth_deg - 45.0).abs() > 5.0);
        assert!((sc.state().lighting.lights[0].azimuth_deg - 45.0).abs() < 1e-4);
    }
}
