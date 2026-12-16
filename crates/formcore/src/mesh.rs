//! Shared vertex & normalized mesh buffer structures.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use crate::uniforms::RIG_TIER_STATIC_TURNTABLE;

/// Canonical 80-byte GPU vertex layout shared by `formcore`, `formcore-io`, and `formcore-wasm`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct FormVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub joint_indices: [u32; 4],
    pub joint_weights: [f32; 4],
}

impl FormVertex {
    pub const ATTRIBS: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x4,
        3 => Float32x2,
        4 => Uint32x4,
        5 => Float32x4
    ];

    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBS,
        }
    }

    pub fn new(position: [f32; 3], normal: [f32; 3], tangent: [f32; 4], uv: [f32; 2]) -> Self {
        Self {
            position,
            normal,
            tangent,
            uv,
            joint_indices: [0; 4],
            joint_weights: [1.0, 0.0, 0.0, 0.0],
        }
    }
}

/// CPU-side normalized mesh ready for GPU upload or binary transfer.
#[derive(Debug, Clone)]
pub struct FormMesh {
    pub asset_id: String,
    pub vertices: Vec<FormVertex>,
    pub indices: Vec<u32>,
    pub rig_tier: u32,
}

impl FormMesh {
    pub fn new(
        asset_id: impl Into<String>,
        vertices: Vec<FormVertex>,
        indices: Vec<u32>,
    ) -> Self {
        Self {
            asset_id: asset_id.into(),
            vertices,
            indices,
            rig_tier: RIG_TIER_STATIC_TURNTABLE,
        }
    }

    /// Centers the axis-aligned bounding box at `(0, 0, 0)` and uniformly scales vertices
    /// so every point lies within the unit sphere of radius `0.5`.
    pub fn normalize_to_unit_sphere(&mut self) {
        if self.vertices.is_empty() {
            return;
        }
        let mut min_p = Vec3::splat(f32::INFINITY);
        let mut max_p = Vec3::splat(f32::NEG_INFINITY);
        for v in &self.vertices {
            let p = Vec3::from_array(v.position);
            min_p = min_p.min(p);
            max_p = max_p.max(p);
        }
        let center = 0.5 * (min_p + max_p);
        let mut max_r = 0.0_f32;
        for v in &self.vertices {
            let d = Vec3::from_array(v.position) - center;
            max_r = max_r.max(d.length());
        }
        let scale = if max_r > 1e-6 { 0.5 / max_r } else { 1.0 };
        for v in &mut self.vertices {
            let p = (Vec3::from_array(v.position) - center) * scale;
            v.position = p.to_array();
            let n = Vec3::from_array(v.normal);
            if n.length_squared() > 1e-8 {
                v.normal = n.normalize().to_array();
            }
        }
    }
}
