//! Built-in procedural primitives matching `assets/manifest.json`.

use std::f32::consts::{PI, TAU};

use glam::Vec3;

use crate::mesh::{FormMesh, FormVertex};

/// Generates one of the 11 built-in procedural primitives/props defined in `assets/manifest.json`.
pub fn generate_procedural(asset_id: &str) -> Option<FormMesh> {
    match asset_id {
        "proc_sphere" => Some(generate_uv_sphere("proc_sphere", 48, 64, 0.5)),
        "proc_planar_head" => Some(generate_planar_head("proc_planar_head")),
        "proc_bust_proxy" => Some(generate_bust_proxy("proc_bust_proxy", 36)),
        "proc_cylinder" => Some(generate_cylinder("proc_cylinder", 48, 1.0, 0.35)),
        "proc_box" => Some(generate_beveled_box("proc_box", 0.8, 0.02)),
        "proc_cone" => Some(generate_cone("proc_cone", 48, 1.0, 0.42)),
        "proc_torus" => Some(generate_torus("proc_torus", 48, 32, 0.34, 0.14)),
        "proc_cluster" => Some(generate_cluster("proc_cluster")),
        "prop_pen" => Some(generate_prop_pen("prop_pen")),
        "prop_sphere" => Some(generate_uv_sphere("prop_sphere", 32, 48, 0.22)),
        "prop_cup" => Some(generate_prop_cup("prop_cup")),
        _ => None,
    }
}

/// Generates a toggleable matte shadow-receiving ground disc beneath the unit-sphere subject (`y = -0.502`).
pub fn generate_ground_plane() -> FormMesh {
    let segments = 64_u32;
    let radius = 1.65_f32;
    let y = -0.502_f32;
    let mut vertices = Vec::with_capacity((segments + 2) as usize);
    let mut indices = Vec::with_capacity((segments * 3) as usize);
    vertices.push(FormVertex::new(
        [0.0, y, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0, 1.0],
        [0.5, 0.5],
    ));
    for s in 0..=segments {
        let theta = (s as f32 / segments as f32) * TAU;
        let x = theta.sin() * radius;
        let z = theta.cos() * radius;
        vertices.push(FormVertex::new(
            [x, y, z],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.5 + 0.5 * theta.sin(), 0.5 + 0.5 * theta.cos()],
        ));
    }
    for s in 0..segments {
        indices.extend_from_slice(&[0, s + 1, s + 2]);
    }
    FormMesh::new("ground_plane", vertices, indices)
}

/// Generates an oriented shadow-blocker / gobo card positioned along `(azimuth_deg, elevation_deg)` at `r = 1.25`.
pub fn generate_shadow_blocker(azimuth_deg: f32, elevation_deg: f32, size: f32) -> FormMesh {
    let az = azimuth_deg.to_radians();
    let el = elevation_deg.to_radians();
    let dir = Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).normalize_or_zero();
    let center = dir * 1.25;
    let fwd = -dir;
    let up_ref = if fwd.y.abs() > 0.96 { Vec3::Z } else { Vec3::Y };
    let right = up_ref.cross(fwd).normalize_or_zero();
    let up = fwd.cross(right).normalize_or_zero();
    let half = (size * 0.5).clamp(0.05, 1.5);
    let thickness = 0.015_f32;

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let a = center - right * half + up * half + fwd * thickness;
    let b = center + right * half + up * half + fwd * thickness;
    let c = center + right * half - up * half + fwd * thickness;
    let d = center - right * half - up * half + fwd * thickness;
    push_quad_flat(&mut vertices, &mut indices, a, b, c, d);
    let ba = center + right * half + up * half - fwd * thickness;
    let bb = center - right * half + up * half - fwd * thickness;
    let bc = center - right * half - up * half - fwd * thickness;
    let bd = center + right * half - up * half - fwd * thickness;
    push_quad_flat(&mut vertices, &mut indices, ba, bb, bc, bd);
    FormMesh::new("shadow_blocker", vertices, indices)
}

fn push_triangle_flat(
    vertices: &mut Vec<FormVertex>,
    indices: &mut Vec<u32>,
    a: Vec3,
    b: Vec3,
    c: Vec3,
) {
    let ab = b - a;
    let ac = c - a;
    let n = ab.cross(ac).normalize_or_zero();
    let t = ab.normalize_or_zero();
    let base = vertices.len() as u32;
    let norm = n.to_array();
    let tang = [t.x, t.y, t.z, 1.0];
    vertices.push(FormVertex::new(a.to_array(), norm, tang, [0.0, 0.0]));
    vertices.push(FormVertex::new(b.to_array(), norm, tang, [1.0, 0.0]));
    vertices.push(FormVertex::new(c.to_array(), norm, tang, [0.5, 1.0]));
    indices.extend_from_slice(&[base, base + 1, base + 2]);
}

fn push_quad_flat(
    vertices: &mut Vec<FormVertex>,
    indices: &mut Vec<u32>,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    d: Vec3,
) {
    // a=top-left, b=top-right, c=bot-right, d=bot-left -> CCW outward: (a, d, c) and (a, c, b)
    push_triangle_flat(vertices, indices, a, d, c);
    push_triangle_flat(vertices, indices, a, c, b);
}

fn generate_uv_sphere(asset_id: &str, rings: u32, segments: u32, radius: f32) -> FormMesh {
    let mut vertices = Vec::with_capacity(((rings + 1) * (segments + 1)) as usize);
    let mut indices = Vec::with_capacity((rings * segments * 6) as usize);

    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let phi = v * PI;
        let sin_phi = phi.sin();
        let cos_phi = phi.cos();

        for s in 0..=segments {
            let u = s as f32 / segments as f32;
            let theta = u * TAU;
            let sin_theta = theta.sin();
            let cos_theta = theta.cos();

            let nx = sin_phi * cos_theta;
            let ny = cos_phi;
            let nz = sin_phi * sin_theta;
            let tx = -sin_theta;
            let tz = cos_theta;

            vertices.push(FormVertex::new(
                [nx * radius, ny * radius, nz * radius],
                [nx, ny, nz],
                [tx, 0.0, tz, 1.0],
                [u, v],
            ));
        }
    }

    let stride = segments + 1;
    for r in 0..rings {
        for s in 0..segments {
            let i0 = r * stride + s;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
        }
    }

    FormMesh::new(asset_id, vertices, indices)
}

/// Generates a faceted Asaro-style planar study head proxy with crisp facial planes
/// (cranium, brow ridge, eye sockets, nose bridge, cheekbones, jaw, chin, and neck).
fn generate_planar_head(asset_id: &str) -> FormMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    // Helper: deforms a unit sphere point into an angular head + neck proxy, then subdivides
    // an octahedron / icosphere cleanly with flat per-face normals so planes read crisply.
    fn deform_head(p: Vec3) -> Vec3 {
        let mut q = Vec3::new(p.x * 0.72, p.y * 1.0, p.z * 0.84);
        // Flatten side temporal planes
        if q.x.abs() > 0.45 {
            q.x = q.x.signum() * (0.45 + (q.x.abs() - 0.45) * 0.38);
        }
        // Taper lower jaw / chin
        if q.y < -0.1 {
            let jaw_t = ((-q.y - 0.1) / 0.9).clamp(0.0, 1.0);
            q.x *= 1.0 - 0.42 * jaw_t;
            if q.z > 0.0 {
                q.z *= 1.0 - 0.22 * jaw_t;
            } else {
                q.z *= 1.0 - 0.55 * jaw_t;
            }
        }
        // Brow ridge prominence
        if q.z > 0.25 && q.y > -0.05 && q.y < 0.28 {
            let brow = 1.0 - ((q.y - 0.12).abs() / 0.16).clamp(0.0, 1.0);
            q.z += 0.09 * brow;
        }
        // Subtle eye socket recess below brow
        if q.z > 0.35 && q.y > -0.22 && q.y < 0.04 && q.x.abs() > 0.10 && q.x.abs() < 0.42 {
            q.z -= 0.06;
        }
        // Nose bridge wedge along center front
        if q.z > 0.35 && q.y > -0.34 && q.y < 0.10 && q.x.abs() < 0.14 {
            let nose_w = 1.0 - (q.x.abs() / 0.14);
            let nose_h = 1.0 - ((q.y + 0.16).abs() / 0.22).clamp(0.0, 1.0);
            q.z += 0.14 * nose_w * nose_h;
        }
        // Cheekbone shelf
        if q.z > 0.15 && q.y > -0.35 && q.y < -0.05 && q.x.abs() > 0.22 && q.x.abs() < 0.56 {
            q.z += 0.06;
        }
        q
    }

    // Faceted 10x14 lat-lon planar grid so every quad splits into crisp planar facets.
    let rings = 10_u32;
    let segments = 14_u32;
    let mut grid = vec![Vec3::ZERO; ((rings + 1) * (segments + 1)) as usize];

    for r in 0..=rings {
        let phi = (r as f32 / rings as f32) * PI;
        for s in 0..=segments {
            let theta = (s as f32 / segments as f32) * TAU;
            let unit = Vec3::new(phi.sin() * theta.sin(), phi.cos(), phi.sin() * theta.cos());
            grid[(r * (segments + 1) + s) as usize] = deform_head(unit);
        }
    }

    let stride = segments + 1;
    for r in 0..rings {
        for s in 0..segments {
            let a = grid[(r * stride + s) as usize];
            let b = grid[(r * stride + s + 1) as usize];
            let c = grid[((r + 1) * stride + s + 1) as usize];
            let d = grid[((r + 1) * stride + s) as usize];
            if r == 0 {
                push_triangle_flat(&mut vertices, &mut indices, a, d, c);
            } else if r + 1 == rings {
                push_triangle_flat(&mut vertices, &mut indices, a, c, b);
            } else {
                push_quad_flat(&mut vertices, &mut indices, a, b, c, d);
            }
        }
    }

    // Add neck column beneath chin.
    let neck_segs = 10_u32;
    for s in 0..neck_segs {
        let t0 = (s as f32 / neck_segs as f32) * TAU;
        let t1 = ((s + 1) as f32 / neck_segs as f32) * TAU;
        let rx = 0.29;
        let rz = 0.31;
        let y_top = -0.68;
        let y_bot = -1.24;
        let z_off = -0.06;
        let p0 = Vec3::new(t0.sin() * rx, y_top, t0.cos() * rz + z_off);
        let p1 = Vec3::new(t1.sin() * rx, y_top, t1.cos() * rz + z_off);
        let p2 = Vec3::new(t1.sin() * rx * 1.12, y_bot, t1.cos() * rz * 1.12 + z_off);
        let p3 = Vec3::new(t0.sin() * rx * 1.12, y_bot, t0.cos() * rz * 1.12 + z_off);
        push_quad_flat(&mut vertices, &mut indices, p0, p1, p2, p3);
    }

    let mut mesh = FormMesh::new(asset_id, vertices, indices);
    mesh.normalize_to_unit_sphere();
    mesh
}

/// Smooth lathe + shoulder bust proxy (`proc_bust_proxy`).
fn generate_bust_proxy(asset_id: &str, segments: u32) -> FormMesh {
    // Profile (radius_x, y, radius_z, z_offset) from top of cranium down to chest base.
    let profile: &[(f32, f32, f32, f32)] = &[
        (0.01, 0.96, 0.01, -0.02),
        (0.28, 0.86, 0.34, -0.02),
        (0.40, 0.62, 0.48, -0.01),
        (0.41, 0.32, 0.47, 0.03),
        (0.36, 0.02, 0.43, 0.05),
        (0.27, -0.24, 0.34, 0.04),
        (0.21, -0.44, 0.24, -0.04),
        (0.23, -0.66, 0.25, -0.06),
        (0.68, -0.86, 0.34, -0.05),
        (0.76, -1.16, 0.36, -0.05),
        (0.01, -1.18, 0.01, -0.05),
    ];

    let rings = profile.len() as u32;
    let mut vertices = Vec::with_capacity((rings * (segments + 1)) as usize);
    let mut indices = Vec::with_capacity(((rings - 1) * segments * 6) as usize);

    for (r_idx, &(rx, y, rz, z_off)) in profile.iter().enumerate() {
        let v = r_idx as f32 / (rings - 1) as f32;
        for s in 0..=segments {
            let u = s as f32 / segments as f32;
            let theta = u * TAU;
            let pos = Vec3::new(theta.sin() * rx, y, theta.cos() * rz + z_off);
            let radial = Vec3::new(theta.sin() / rx.max(0.05), 0.15, theta.cos() / rz.max(0.05))
                .normalize_or_zero();
            let tangent = Vec3::new(theta.cos(), 0.0, -theta.sin()).normalize_or_zero();
            vertices.push(FormVertex::new(
                pos.to_array(),
                radial.to_array(),
                [tangent.x, tangent.y, tangent.z, 1.0],
                [u, v],
            ));
        }
    }

    let stride = segments + 1;
    for r in 0..(rings - 1) {
        for s in 0..segments {
            let i0 = r * stride + s;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i3, i0, i3, i1]);
        }
    }

    // Accumulate smooth outward normals from CCW triangles and stitch seam normals.
    let mut accum = vec![Vec3::ZERO; vertices.len()];
    for tri in indices.chunks_exact(3) {
        let p0 = Vec3::from_array(vertices[tri[0] as usize].position);
        let p1 = Vec3::from_array(vertices[tri[1] as usize].position);
        let p2 = Vec3::from_array(vertices[tri[2] as usize].position);
        let fn_vec = (p1 - p0).cross(p2 - p0);
        accum[tri[0] as usize] += fn_vec;
        accum[tri[1] as usize] += fn_vec;
        accum[tri[2] as usize] += fn_vec;
    }
    for r in 0..rings {
        let first = (r * stride) as usize;
        let last = (r * stride + segments) as usize;
        let combined = accum[first] + accum[last];
        accum[first] = combined;
        accum[last] = combined;
    }
    for (v, n) in vertices.iter_mut().zip(accum.into_iter()) {
        let unit = n.normalize_or_zero();
        v.normal = if unit.length_squared() > 1e-6 {
            unit.to_array()
        } else {
            [0.0, 1.0, 0.0]
        };
    }

    let mut mesh = FormMesh::new(asset_id, vertices, indices);
    mesh.normalize_to_unit_sphere();
    mesh
}

fn generate_cylinder(asset_id: &str, segments: u32, height: f32, radius: f32) -> FormMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let half_h = height * 0.5;

    // Side band
    let side_start = vertices.len() as u32;
    for row in 0..=1 {
        let y = if row == 0 { half_h } else { -half_h };
        let v = row as f32;
        for s in 0..=segments {
            let u = s as f32 / segments as f32;
            let theta = u * TAU;
            let nx = theta.sin();
            let nz = theta.cos();
            vertices.push(FormVertex::new(
                [nx * radius, y, nz * radius],
                [nx, 0.0, nz],
                [nz, 0.0, -nx, 1.0],
                [u, v],
            ));
        }
    }
    let stride = segments + 1;
    for s in 0..segments {
        let i0 = side_start + s;
        let i1 = i0 + 1;
        let i2 = i0 + stride;
        let i3 = i2 + 1;
        indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
    }

    // Top & bottom caps
    for &(y, ny, flip) in &[(half_h, 1.0_f32, false), (-half_h, -1.0_f32, true)] {
        let center_idx = vertices.len() as u32;
        vertices.push(FormVertex::new([0.0, y, 0.0], [0.0, ny, 0.0], [1.0, 0.0, 0.0, 1.0], [0.5, 0.5]));
        let ring_start = vertices.len() as u32;
        for s in 0..=segments {
            let theta = (s as f32 / segments as f32) * TAU;
            let x = theta.sin() * radius;
            let z = theta.cos() * radius;
            vertices.push(FormVertex::new(
                [x, y, z],
                [0.0, ny, 0.0],
                [1.0, 0.0, 0.0, 1.0],
                [0.5 + 0.5 * theta.sin(), 0.5 + 0.5 * theta.cos()],
            ));
        }
        for s in 0..segments {
            if flip {
                indices.extend_from_slice(&[center_idx, ring_start + s + 1, ring_start + s]);
            } else {
                indices.extend_from_slice(&[center_idx, ring_start + s, ring_start + s + 1]);
            }
        }
    }

    let mut mesh = FormMesh::new(asset_id, vertices, indices);
    mesh.normalize_to_unit_sphere();
    mesh
}

fn generate_beveled_box(asset_id: &str, size: f32, bevel: f32) -> FormMesh {
    // Subdivided cube whose vertices are clamped onto a rounded inner box for crisp bevel highlights.
    let half = (size * 0.5).max(0.05);
    let r = bevel.clamp(0.005, half * 0.25);
    let inner = half - r;
    let segs = 6_u32;

    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let faces: [(Vec3, Vec3, Vec3); 6] = [
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
    ];

    for (n_axis, u_axis, v_axis) in faces {
        let base = vertices.len() as u32;
        for iy in 0..=segs {
            let fy = iy as f32 / segs as f32;
            for ix in 0..=segs {
                let fx = ix as f32 / segs as f32;
                let cube_p = n_axis * half
                    + u_axis * ((fx * 2.0 - 1.0) * half)
                    + v_axis * ((fy * 2.0 - 1.0) * half);
                let clamped = cube_p.clamp(Vec3::splat(-inner), Vec3::splat(inner));
                let normal = (cube_p - clamped).normalize_or_zero();
                let final_n = if normal.length_squared() > 1e-6 {
                    normal
                } else {
                    n_axis
                };
                let pos = clamped + final_n * r;
                let tang = u_axis;
                vertices.push(FormVertex::new(
                    pos.to_array(),
                    final_n.to_array(),
                    [tang.x, tang.y, tang.z, 1.0],
                    [fx, fy],
                ));
            }
        }
        let stride = segs + 1;
        for iy in 0..segs {
            for ix in 0..segs {
                let i0 = base + iy * stride + ix;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
            }
        }
    }

    let mut mesh = FormMesh::new(asset_id, vertices, indices);
    mesh.normalize_to_unit_sphere();
    mesh
}

fn generate_cone(asset_id: &str, segments: u32, height: f32, radius: f32) -> FormMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let half_h = height * 0.5;
    let slope = radius / height.max(1e-4);

    // Side triangles (each slice has clean apex + base normals so lighting stays crisp)
    for s in 0..segments {
        let t0 = (s as f32 / segments as f32) * TAU;
        let t1 = ((s + 1) as f32 / segments as f32) * TAU;
        let tm = 0.5 * (t0 + t1);
        let p_apex = Vec3::new(0.0, half_h, 0.0);
        let p0 = Vec3::new(t0.sin() * radius, -half_h, t0.cos() * radius);
        let p1 = Vec3::new(t1.sin() * radius, -half_h, t1.cos() * radius);

        let n0 = Vec3::new(t0.sin(), slope, t0.cos()).normalize();
        let n1 = Vec3::new(t1.sin(), slope, t1.cos()).normalize();
        let nm = Vec3::new(tm.sin(), slope, tm.cos()).normalize();

        let base = vertices.len() as u32;
        vertices.push(FormVertex::new(p_apex.to_array(), nm.to_array(), [1.0, 0.0, 0.0, 1.0], [0.5, 0.0]));
        vertices.push(FormVertex::new(p0.to_array(), n0.to_array(), [t0.cos(), 0.0, -t0.sin(), 1.0], [0.0, 1.0]));
        vertices.push(FormVertex::new(p1.to_array(), n1.to_array(), [t1.cos(), 0.0, -t1.sin(), 1.0], [1.0, 1.0]));
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    // Bottom cap
    let center_idx = vertices.len() as u32;
    vertices.push(FormVertex::new([0.0, -half_h, 0.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0, 1.0], [0.5, 0.5]));
    let ring_start = vertices.len() as u32;
    for s in 0..=segments {
        let theta = (s as f32 / segments as f32) * TAU;
        vertices.push(FormVertex::new(
            [theta.sin() * radius, -half_h, theta.cos() * radius],
            [0.0, -1.0, 0.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.5 + 0.5 * theta.sin(), 0.5 + 0.5 * theta.cos()],
        ));
    }
    for s in 0..segments {
        indices.extend_from_slice(&[center_idx, ring_start + s + 1, ring_start + s]);
    }

    let mut mesh = FormMesh::new(asset_id, vertices, indices);
    mesh.normalize_to_unit_sphere();
    mesh
}

fn generate_torus(
    asset_id: &str,
    major_segs: u32,
    minor_segs: u32,
    major_r: f32,
    minor_r: f32,
) -> FormMesh {
    let mut vertices = Vec::with_capacity(((major_segs + 1) * (minor_segs + 1)) as usize);
    let mut indices = Vec::with_capacity((major_segs * minor_segs * 6) as usize);

    for i in 0..=major_segs {
        let u = i as f32 / major_segs as f32;
        let phi = u * TAU;
        let cos_p = phi.cos();
        let sin_p = phi.sin();
        let tangent = Vec3::new(-sin_p, 0.0, cos_p);

        for j in 0..=minor_segs {
            let v = j as f32 / minor_segs as f32;
            let theta = v * TAU;
            let cos_t = theta.cos();
            let sin_t = theta.sin();

            let r = major_r + minor_r * cos_t;
            let pos = Vec3::new(r * cos_p, minor_r * sin_t, r * sin_p);
            let normal = Vec3::new(cos_t * cos_p, sin_t, cos_t * sin_p).normalize();
            vertices.push(FormVertex::new(
                pos.to_array(),
                normal.to_array(),
                [tangent.x, tangent.y, tangent.z, 1.0],
                [u, v],
            ));
        }
    }

    let stride = minor_segs + 1;
    for i in 0..major_segs {
        for j in 0..minor_segs {
            let i0 = i * stride + j;
            let i1 = i0 + stride;
            let i2 = i0 + 1;
            let i3 = i1 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i2, i3, i1]);
        }
    }

    let mut mesh = FormMesh::new(asset_id, vertices, indices);
    mesh.normalize_to_unit_sphere();
    mesh
}

fn append_mesh_offset(dst: &mut FormMesh, src: FormMesh, offset: Vec3) {
    let base = dst.vertices.len() as u32;
    for mut v in src.vertices {
        v.position[0] += offset.x;
        v.position[1] += offset.y;
        v.position[2] += offset.z;
        dst.vertices.push(v);
    }
    for idx in src.indices {
        dst.indices.push(base + idx);
    }
}

fn generate_cluster(asset_id: &str) -> FormMesh {
    let mut combined = FormMesh::new(asset_id, Vec::new(), Vec::new());
    let sphere = generate_uv_sphere("sub_sphere", 24, 32, 0.28);
    let box_m = generate_beveled_box("sub_box", 0.44, 0.015);
    let cyl = generate_cylinder("sub_cyl", 28, 0.56, 0.18);
    let cone = generate_cone("sub_cone", 28, 0.52, 0.22);

    append_mesh_offset(&mut combined, box_m, Vec3::new(-0.24, -0.06, -0.08));
    append_mesh_offset(&mut combined, sphere, Vec3::new(0.24, 0.02, 0.12));
    append_mesh_offset(&mut combined, cyl, Vec3::new(-0.08, 0.06, 0.28));
    append_mesh_offset(&mut combined, cone, Vec3::new(0.06, 0.10, -0.26));

    combined.normalize_to_unit_sphere();
    combined
}

/// Appends a smooth outward-CCW frustum/band between `(r_top, y_top)` and `(r_bot, y_bot)`
/// using explicit analytical normals `normal_dir_fn(theta)`.
#[allow(clippy::too_many_arguments)]
fn append_lathe_band(
    vertices: &mut Vec<FormVertex>,
    indices: &mut Vec<u32>,
    segments: u32,
    r_top: f32,
    y_top: f32,
    r_bot: f32,
    y_bot: f32,
    slope_y: f32,
) {
    let base = vertices.len() as u32;
    let ny_sign = if slope_y.is_finite() { slope_y } else { 0.0 };
    for row in 0..=1 {
        let (r, y, v) = if row == 0 {
            (r_top, y_top, 0.0_f32)
        } else {
            (r_bot, y_bot, 1.0_f32)
        };
        for s in 0..=segments {
            let u = s as f32 / segments as f32;
            let theta = u * TAU;
            let sx = theta.sin();
            let cz = theta.cos();
            let n = Vec3::new(sx, ny_sign, cz).normalize_or_zero();
            let tang = Vec3::new(cz, 0.0, -sx).normalize_or_zero();
            vertices.push(FormVertex::new(
                [sx * r, y, cz * r],
                n.to_array(),
                [tang.x, tang.y, tang.z, 1.0],
                [u, v],
            ));
        }
    }
    let stride = segments + 1;
    for s in 0..segments {
        let i0 = base + s;
        let i1 = i0 + 1;
        let i2 = i0 + stride;
        let i3 = i2 + 1;
        indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
    }
}

fn append_disc_cap(
    vertices: &mut Vec<FormVertex>,
    indices: &mut Vec<u32>,
    segments: u32,
    y: f32,
    radius: f32,
    up_facing: bool,
) {
    let ny = if up_facing { 1.0_f32 } else { -1.0_f32 };
    let center_idx = vertices.len() as u32;
    vertices.push(FormVertex::new(
        [0.0, y, 0.0],
        [0.0, ny, 0.0],
        [1.0, 0.0, 0.0, 1.0],
        [0.5, 0.5],
    ));
    let ring_start = vertices.len() as u32;
    for s in 0..=segments {
        let theta = (s as f32 / segments as f32) * TAU;
        let sx = theta.sin();
        let cz = theta.cos();
        vertices.push(FormVertex::new(
            [sx * radius, y, cz * radius],
            [0.0, ny, 0.0],
            [1.0, 0.0, 0.0, 1.0],
            [0.5 + 0.5 * sx, 0.5 + 0.5 * cz],
        ));
    }
    for s in 0..segments {
        if up_facing {
            indices.extend_from_slice(&[center_idx, ring_start + s, ring_start + s + 1]);
        } else {
            indices.extend_from_slice(&[center_idx, ring_start + s + 1, ring_start + s]);
        }
    }
}

fn append_ring_annulus(
    vertices: &mut Vec<FormVertex>,
    indices: &mut Vec<u32>,
    segments: u32,
    y: f32,
    r_inner: f32,
    r_outer: f32,
    up_facing: bool,
) {
    let ny = if up_facing { 1.0_f32 } else { -1.0_f32 };
    let base = vertices.len() as u32;
    for row in 0..=1 {
        let r = if row == 0 { r_inner } else { r_outer };
        for s in 0..=segments {
            let u = s as f32 / segments as f32;
            let theta = u * TAU;
            let sx = theta.sin();
            let cz = theta.cos();
            vertices.push(FormVertex::new(
                [sx * r, y, cz * r],
                [0.0, ny, 0.0],
                [cz, 0.0, -sx, 1.0],
                [u, row as f32],
            ));
        }
    }
    let stride = segments + 1;
    for s in 0..segments {
        let i0 = base + s;
        let i1 = i0 + 1;
        let i2 = i0 + stride;
        let i3 = i2 + 1;
        if up_facing {
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        } else {
            indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
        }
    }
}

/// Generates a tapered artist stylus / pen prop (`prop_pen`) aligned along `+Y` with nib at `-Y`.
fn generate_prop_pen(asset_id: &str) -> FormMesh {
    let segs = 24_u32;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let r_body = 0.025_f32;
    let r_collar = 0.027_f32;
    let r_tip = 0.0025_f32;
    let r_cap = 0.019_f32;

    // Top beveled eraser/button cap (+0.37 down to +0.31)
    append_disc_cap(&mut vertices, &mut indices, segs, 0.37, r_cap, true);
    append_lathe_band(&mut vertices, &mut indices, segs, r_cap, 0.37, r_body, 0.32, 0.14);
    // Main stylus barrel (+0.32 down to -0.18)
    append_lathe_band(&mut vertices, &mut indices, segs, r_body, 0.32, r_body, -0.18, 0.0);
    // Subtle grip collar (-0.18 down to -0.25)
    append_lathe_band(&mut vertices, &mut indices, segs, r_collar, -0.18, r_collar, -0.25, 0.0);
    // Tapered nib cone (-0.25 down to -0.41)
    let nib_slope = -(r_collar - r_tip) / 0.16;
    append_lathe_band(&mut vertices, &mut indices, segs, r_collar, -0.25, r_tip, -0.41, nib_slope);
    append_disc_cap(&mut vertices, &mut indices, segs, -0.41, r_tip, false);

    FormMesh::new(asset_id, vertices, indices)
}

/// Generates a tapered ceramic cup/mug prop (`prop_cup`) with hollow rim and C-handle on `+X`.
fn generate_prop_cup(asset_id: &str) -> FormMesh {
    let segs = 36_u32;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let y_top = 0.165_f32;
    let y_bot = -0.165_f32;
    let y_inner_bot = -0.138_f32;
    let r_outer_top = 0.145_f32;
    let r_outer_bot = 0.112_f32;
    let r_inner_top = 0.125_f32;
    let r_inner_bot = 0.096_f32;

    // Outer wall (slopes outward from bottom to top, normal points slightly -Y)
    let outer_slope = -(r_outer_top - r_outer_bot) / (y_top - y_bot);
    append_lathe_band(
        &mut vertices,
        &mut indices,
        segs,
        r_outer_top,
        y_top,
        r_outer_bot,
        y_bot,
        outer_slope,
    );
    // Top rim annulus
    append_ring_annulus(&mut vertices, &mut indices, segs, y_top, r_inner_top, r_outer_top, true);
    // Bottom outer disc
    append_disc_cap(&mut vertices, &mut indices, segs, y_bot, r_outer_bot, false);

    // Inner cavity wall (reversed winding & inward normal)
    let inner_base = vertices.len() as u32;
    let inner_slope = (r_inner_top - r_inner_bot) / (y_top - y_inner_bot);
    for row in 0..=1 {
        let (r, y, v) = if row == 0 {
            (r_inner_top, y_top, 0.0_f32)
        } else {
            (r_inner_bot, y_inner_bot, 1.0_f32)
        };
        for s in 0..=segs {
            let u = s as f32 / segs as f32;
            let theta = u * TAU;
            let sx = theta.sin();
            let cz = theta.cos();
            let n = Vec3::new(-sx, inner_slope, -cz).normalize_or_zero();
            let tang = Vec3::new(-cz, 0.0, sx).normalize_or_zero();
            vertices.push(FormVertex::new(
                [sx * r, y, cz * r],
                n.to_array(),
                [tang.x, tang.y, tang.z, 1.0],
                [u, v],
            ));
        }
    }
    let stride = segs + 1;
    for s in 0..segs {
        let i0 = inner_base + s;
        let i1 = i0 + 1;
        let i2 = i0 + stride;
        let i3 = i2 + 1;
        indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
    }
    // Inner cavity floor
    append_disc_cap(&mut vertices, &mut indices, segs, y_inner_bot, r_inner_bot, true);

    // Curved C-handle swept along +X
    let path_steps = 16_u32;
    let tube_segs = 12_u32;
    let tube_r = 0.018_f32;
    let mut path_pts = Vec::with_capacity((path_steps + 1) as usize);
    for i in 0..=path_steps {
        let t = i as f32 / path_steps as f32;
        let ang = (t - 0.5) * PI; // -pi/2 .. +pi/2
        let y = (0.5 - t) * 0.19;
        let x_wall = r_outer_bot + (r_outer_top - r_outer_bot) * (1.0 - t) * 0.8 + 0.005;
        let x = x_wall + ang.cos() * 0.088 - 0.012;
        path_pts.push(Vec3::new(x, y, 0.0));
    }

    let handle_base = vertices.len() as u32;
    for (i, &center) in path_pts.iter().enumerate() {
        let tang = if i == 0 {
            (path_pts[1] - path_pts[0]).normalize_or_zero()
        } else if i == path_pts.len() - 1 {
            (path_pts[i] - path_pts[i - 1]).normalize_or_zero()
        } else {
            (path_pts[i + 1] - path_pts[i - 1]).normalize_or_zero()
        };
        let binorm = Vec3::Z;
        let norm_frame = binorm.cross(tang).normalize_or_zero();
        let u = i as f32 / path_steps as f32;
        for j in 0..=tube_segs {
            let v = j as f32 / tube_segs as f32;
            let phi = v * TAU;
            let radial = (norm_frame * phi.cos() + binorm * phi.sin()).normalize_or_zero();
            let pos = center + radial * tube_r;
            vertices.push(FormVertex::new(
                pos.to_array(),
                radial.to_array(),
                [tang.x, tang.y, tang.z, 1.0],
                [u, v],
            ));
        }
    }
    let tube_stride = tube_segs + 1;
    for i in 0..path_steps {
        for j in 0..tube_segs {
            let i0 = handle_base + i * tube_stride + j;
            let i1 = i0 + tube_stride;
            let i2 = i0 + 1;
            let i3 = i1 + 1;
            // Frame `(norm_frame, binorm, tang)` is right-handed (`norm_frame x binorm = tang`)
            indices.extend_from_slice(&[i0, i2, i1, i2, i3, i1]);
        }
    }

    FormMesh::new(asset_id, vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eleven_procedural_primitives_and_props_are_valid_and_unit_normalized() {
        for id in [
            "proc_sphere",
            "proc_planar_head",
            "proc_bust_proxy",
            "proc_cylinder",
            "proc_box",
            "proc_cone",
            "proc_torus",
            "proc_cluster",
            "prop_pen",
            "prop_sphere",
            "prop_cup",
        ] {
            let mesh = generate_procedural(id).expect("primitive should exist");
            assert!(!mesh.vertices.is_empty(), "{id} has no vertices");
            assert!(!mesh.indices.is_empty(), "{id} has no indices");
            assert_eq!(mesh.indices.len() % 3, 0, "{id} indices must be triangles");
            for &idx in &mesh.indices {
                assert!((idx as usize) < mesh.vertices.len(), "{id} index out of bounds");
            }
            for v in &mesh.vertices {
                let p = Vec3::from_array(v.position);
                let n = Vec3::from_array(v.normal);
                assert!(p.is_finite(), "{id} non-finite position");
                assert!(n.is_finite(), "{id} non-finite normal");
                assert!(p.length() <= 0.501, "{id} radius exceeded 0.5: {}", p.length());
                assert!(
                    (n.length() - 1.0).abs() < 1e-2,
                    "{id} normal not unit length: {}",
                    n.length()
                );
            }
            for tri in mesh.indices.chunks_exact(3) {
                let v0 = &mesh.vertices[tri[0] as usize];
                let v1 = &mesh.vertices[tri[1] as usize];
                let v2 = &mesh.vertices[tri[2] as usize];
                let e1 = Vec3::from_array(v1.position) - Vec3::from_array(v0.position);
                let e2 = Vec3::from_array(v2.position) - Vec3::from_array(v0.position);
                let face_n = e1.cross(e2);
                if face_n.length_squared() > 1e-10 {
                    let avg_n = Vec3::from_array(v0.normal)
                        + Vec3::from_array(v1.normal)
                        + Vec3::from_array(v2.normal);
                    assert!(
                        face_n.dot(avg_n) > 0.0,
                        "{id} triangle has inverted CCW winding relative to vertex normals"
                    );
                }
            }
        }
        assert!(generate_procedural("missing_id").is_none());
    }
}
