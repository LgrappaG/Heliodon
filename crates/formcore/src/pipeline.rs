//! 3-stage headless & surface `wgpu 31` rendering pipeline for Heliodon.

use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

use bytemuck::bytes_of;
use glam::{Mat3, Mat4, Vec3};
use wgpu::{
    Adapter, AddressMode, BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout,
    BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingResource, BindingType, BlendState,
    Buffer, BufferBindingType, BufferDescriptor, BufferUsages, Color, ColorTargetState,
    ColorWrites, CommandEncoder, CommandEncoderDescriptor, CompareFunction, DepthBiasState,
    DepthStencilState, Device, DeviceDescriptor, Extent3d, Face, FilterMode, FragmentState,
    FrontFace, Instance, InstanceDescriptor, Limits, LoadOp, MipmapFilterMode, MultisampleState,
    Operations, Origin3d, PipelineCompilationOptions, PipelineLayout, PipelineLayoutDescriptor,
    PolygonMode, PowerPreference, PrimitiveState, PrimitiveTopology, Queue,
    RenderPassColorAttachment, RenderPassDepthStencilAttachment, RenderPassDescriptor,
    RenderPipeline, RenderPipelineDescriptor, RequestAdapterOptions, Sampler, SamplerBindingType,
    SamplerDescriptor, ShaderModule, ShaderModuleDescriptor, ShaderSource, ShaderStages,
    StencilState, StoreOp, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect,
    TextureDescriptor, TextureDimension, TextureFormat, TextureFormatFeatureFlags,
    TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension,
    VertexState,
};
#[cfg(not(target_arch = "wasm32"))]
use wgpu::TexelCopyBufferInfo;

use crate::capability::{probe_adapter_tier, SurfaceTargetProfile, TierConfig};
use crate::color::{linear_srgb_to_oklab_l, srgb_to_linear};
use crate::guides::{build_guide_vertices_with_slots, GuideVertex};
use crate::hand_rig::{
    compute_hand_socket_transform, evaluate_hand_rig, prop_socket_local_transform, HandRigSkeleton,
};
use crate::hdri::{
    build_prefiltered_ibl, cached_procedural_ibl, pack_hdr_rgba16f, pack_hdr_rgba8_tier2,
    PrefilteredIbl,
};
use crate::mesh::{FormMesh, FormVertex};
#[cfg(not(target_arch = "wasm32"))]
use crate::png_card::{encode_rgba8_png_with_state, resolve_contact_sheet_cameras};
use crate::procedural::{generate_ground_plane, generate_procedural, generate_shadow_blocker};
use crate::sss_lut::{cached_penner_sss_lut, SSS_LUT_HEIGHT, SSS_LUT_WIDTH};
use crate::state::{
    viewport_3d_rect, GoboMode, HandSocketKind, HdriSource, HeliodonState, PerspectiveGridMode,
    ProjectionMode, RefViewMode, StateController, TransformToolMode, TurntableDeg,
    MAX_SCENE_SLOTS,
};
use crate::textures::{
    build_gobo_mip_chain_from_png, build_matcap_mip_chain_from_png, cached_builtin_gobo,
    cached_builtin_matcap, decode_ref_photo_png, prepare_ref_photo_rgba8, CpuTextureMipChain,
};
use crate::uniforms::{
    CameraUniforms, GizmoUniforms, GuideUniforms, LightRigUniforms, MaterialUniforms,
    PostProcessUniforms, SkinningUniforms, SlotTransformUniforms, GUIDE_PASS_BACK,
    GUIDE_PASS_FRONT, MATERIAL_FLAG_GROUND_PLANE, MATERIAL_PRESET_MATTE_CLAY,
    POST_OVERLAY_GIZMOS_ACTIVE, SKIN_FLAG_MIRROR_X, SLOT_FLAG_MIRROR_X, SLOT_FLAG_MULTI_ACTIVE,
    SLOT_FLAG_SELECTED, SLOT_FLAG_SKINNED,
};

const SHADOW_WGSL: &str = include_str!("../shaders/shadow.wgsl");
const FORWARD_PBR_WGSL: &str = include_str!("../shaders/forward_pbr.wgsl");
const RESOLVE_POST_WGSL: &str = include_str!("../shaders/resolve_post.wgsl");
const GIZMO_LIGHTS_WGSL: &str = include_str!("../shaders/gizmo_lights.wgsl");

#[derive(Debug, Clone, Copy)]
pub struct HeadlessConfig {
    pub profile: SurfaceTargetProfile,
    pub force_tier2: bool,
    pub force_fallback_adapter: bool,
    /// Overrides auto 4x MSAA selection when `Some(false)` (forces 1x).
    pub msaa_enabled: Option<bool>,
    /// Overrides the tier's default shadow map size (clamped to `[256, max_texture_dimension_2d]`).
    pub shadow_map_size_override: Option<u32>,
}

impl Default for HeadlessConfig {
    fn default() -> Self {
        Self {
            profile: SurfaceTargetProfile::DesktopOrKrita,
            force_tier2: false,
            force_fallback_adapter: false,
            msaa_enabled: None,
            shadow_map_size_override: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RenderedFrame {
    pub width: u32,
    pub height: u32,
    pub tier_level: u32,
    pub rgba8: Vec<u8>,
}

#[derive(Debug)]
pub enum RenderError {
    NoAdapter(String),
    DeviceInit(String),
    AssetNotFound(String),
    EmptyMesh,
    InvalidDimensions,
    GpuPoll(String),
    BufferMap(String),
    PngEncode(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickedPixelResult {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
    pub oklab_l_pct: f32,
    pub h_deg: f32,
    pub s_pct: f32,
    pub l_pct: f32,
    pub hex: [u8; 7],
}

/// Encodes tightly packed RGBA8 pixels into PNG bytes (preserving full alpha).
pub fn encode_rgba8_png(width: u32, height: u32, rgba8: &[u8]) -> Result<Vec<u8>, RenderError> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or(RenderError::InvalidDimensions)?;
    if width == 0 || height == 0 || rgba8.len() != expected {
        return Err(RenderError::InvalidDimensions);
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder.set_filter(png::Filter::Sub);
        let mut writer = encoder
            .write_header()
            .map_err(|e| RenderError::PngEncode(e.to_string()))?;
        writer
            .write_image_data(rgba8)
            .map_err(|e| RenderError::PngEncode(e.to_string()))?;
    }
    Ok(out)
}

/// O(1) non-stalling eyedropper pixel sampler reading from a cached RGBA8 frame.
pub fn pick_pixel_from_rgba8(
    rgba8: &[u8],
    width: u32,
    height: u32,
    x_px: u32,
    y_px: u32,
) -> Option<PickedPixelResult> {
    if width == 0 || height == 0 || x_px >= width || y_px >= height {
        return None;
    }
    let idx = (y_px as usize)
        .checked_mul(width as usize)?
        .checked_add(x_px as usize)?
        .checked_mul(4)?;
    if idx + 4 > rgba8.len() {
        return None;
    }
    let [r, g, b, a] = [rgba8[idx], rgba8[idx + 1], rgba8[idx + 2], rgba8[idx + 3]];
    let lin = [
        srgb_to_linear(r as f32 / 255.0),
        srgb_to_linear(g as f32 / 255.0),
        srgb_to_linear(b as f32 / 255.0),
    ];
    let oklab_l_pct = (linear_srgb_to_oklab_l(lin) * 100.0).clamp(0.0, 100.0);

    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max_c = rf.max(gf).max(bf);
    let min_c = rf.min(gf).min(bf);
    let l = 0.5 * (max_c + min_c);
    let delta = max_c - min_c;
    let (h_deg, s) = if delta < 1e-5 {
        (0.0, 0.0)
    } else {
        let s_val = delta / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
        let h_raw = if (max_c - rf).abs() < 1e-6 {
            ((gf - bf) / delta) % 6.0
        } else if (max_c - gf).abs() < 1e-6 {
            (bf - rf) / delta + 2.0
        } else {
            (rf - gf) / delta + 4.0
        };
        let deg = (h_raw * 60.0).rem_euclid(360.0);
        (deg, s_val.clamp(0.0, 1.0))
    };

    let hex_str = format!("#{:02X}{:02X}{:02X}", r, g, b);
    let mut hex = [0_u8; 7];
    hex.copy_from_slice(hex_str.as_bytes());
    Some(PickedPixelResult {
        r,
        g,
        b,
        a,
        oklab_l_pct,
        h_deg,
        s_pct: s * 100.0,
        l_pct: l * 100.0,
        hex,
    })
}

impl core::fmt::Display for RenderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoAdapter(m) => write!(f, "no compatible GPU adapter: {m}"),
            Self::DeviceInit(m) => write!(f, "device init failed: {m}"),
            Self::AssetNotFound(id) => write!(f, "procedural asset not found: {id}"),
            Self::EmptyMesh => write!(f, "cannot upload empty mesh"),
            Self::InvalidDimensions => write!(f, "render dimensions must be > 0"),
            Self::GpuPoll(m) => write!(f, "GPU poll failed: {m}"),
            Self::BufferMap(m) => write!(f, "staging buffer map failed: {m}"),
            Self::PngEncode(m) => write!(f, "PNG encode failed: {m}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Unpacks `wgpu`'s 256-byte `COPY_BYTES_PER_ROW_ALIGNMENT`-padded readback buffer into
/// `out` starting at `prefix_bytes` (preserving space for a binary header without a second copy).
pub fn unpack_padded_rgba8_into(
    padded: &[u8],
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
    prefix_bytes: usize,
    out: &mut Vec<u8>,
) -> bool {
    let Some(row_bytes) = (width as usize).checked_mul(4) else {
        out.clear();
        return false;
    };
    let stride = padded_bytes_per_row as usize;
    if row_bytes == 0 || height == 0 || stride < row_bytes {
        out.clear();
        return false;
    }
    let Some(last_row_off) = (height as usize - 1).checked_mul(stride) else {
        out.clear();
        return false;
    };
    let Some(min_padded_len) = last_row_off.checked_add(row_bytes) else {
        out.clear();
        return false;
    };
    if padded.len() < min_padded_len {
        out.clear();
        return false;
    }
    let Some(total_tight) = row_bytes.checked_mul(height as usize) else {
        out.clear();
        return false;
    };
    let Some(total_cap) = prefix_bytes.checked_add(total_tight) else {
        out.clear();
        return false;
    };
    out.clear();
    out.resize(prefix_bytes, 0);
    out.reserve(total_tight);
    if stride == row_bytes {
        out.extend_from_slice(&padded[..total_tight]);
    } else {
        for y in 0..(height as usize) {
            let start = y * stride;
            let end = start + row_bytes;
            out.extend_from_slice(&padded[start..end]);
        }
    }
    debug_assert_eq!(out.len(), total_cap);
    true
}

/// Unpacks `wgpu`'s 256-byte `COPY_BYTES_PER_ROW_ALIGNMENT`-padded readback buffer into
/// tightly packed `width * height * 4` RGBA8 bytes.
pub fn unpack_padded_rgba8(
    padded: &[u8],
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
) -> Vec<u8> {
    let mut tight = Vec::new();
    unpack_padded_rgba8_into(padded, width, height, padded_bytes_per_row, 0, &mut tight);
    tight
}

/// Computes `COPY_BYTES_PER_ROW_ALIGNMENT`-aligned row stride for RGBA8 textures,
/// returning `None` if `width` would overflow `u32`.
pub fn try_aligned_rgba8_bytes_per_row(width: u32) -> Option<u32> {
    let unaligned = width.checked_mul(4)?;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    unaligned.checked_div(align)?;
    let ceil_div = unaligned.div_ceil(align);
    ceil_div.checked_mul(align)
}

/// Computes `COPY_BYTES_PER_ROW_ALIGNMENT`-aligned row stride for RGBA8 textures.
pub fn aligned_rgba8_bytes_per_row(width: u32) -> u32 {
    try_aligned_rgba8_bytes_per_row(width).unwrap_or(u32::MAX)
}

struct RenderTargets {
    width: u32,
    height: u32,
    hdr_view: TextureView,
    terminator_view: TextureView,
    gizmo_view: TextureView,
    hdr_msaa_view: Option<TextureView>,
    terminator_msaa_view: Option<TextureView>,
    gizmo_msaa_view: Option<TextureView>,
    depth_view: TextureView,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    resolve_tex: Option<(Texture, TextureView)>,
    post_bg: BindGroup,
    ref_tex_generation: u64,
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325_u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn mat4_normal_matrix(world: Mat4) -> [[f32; 4]; 4] {
    let m3 = Mat3::from_mat4(world);
    if m3.determinant().abs() < 1e-8 || !m3.is_finite() {
        return crate::uniforms::IDENTITY_MAT4;
    }
    let inv_t = m3.inverse().transpose();
    if !inv_t.is_finite() {
        return crate::uniforms::IDENTITY_MAT4;
    }
    Mat4::from_mat3(inv_t).to_cols_array_2d()
}

fn merge_bounding_spheres(acc: Option<(Vec3, f32)>, c: Vec3, r: f32) -> (Vec3, f32) {
    let Some((c0, r0)) = acc else {
        return (c, r);
    };
    let d = c - c0;
    let dist = d.length();
    if dist + r <= r0 {
        return (c0, r0);
    }
    if dist + r0 <= r {
        return (c, r);
    }
    let new_r = 0.5 * (dist + r0 + r);
    let new_c = if dist > 1e-6 {
        c0 + d * ((new_r - r0) / dist)
    } else {
        c0
    };
    (new_c, new_r)
}

#[derive(Clone, PartialEq, Eq)]
struct ShadowPassKey {
    slot_generations: [u64; MAX_SCENE_SLOTS],
    slot_enabled_mask: u8,
    slot_xform_hashes: [u64; MAX_SCENE_SLOTS],
    slot_skin_hashes: [u64; MAX_SCENE_SLOTS],
    ground_plane_enabled: bool,
    key_casts_shadow: bool,
    key_light_view_proj: [u8; 64],
    blocker_enabled: bool,
    blocker_key: Option<(i32, i32, i32)>,
    shadow_map_size: u32,
}

#[derive(Clone, PartialEq, Eq)]
struct ForwardPassKey {
    slot_generations: [u64; MAX_SCENE_SLOTS],
    slot_enabled_mask: u8,
    slot_xform_bytes: [[u8; 144]; MAX_SCENE_SLOTS],
    slot_skin_hashes: [u64; MAX_SCENE_SLOTS],
    ground_plane_enabled: bool,
    shadow_pass_version: u64,
    hdri_source_key: (bool, usize, u64),
    gobo_tex_key: (bool, usize, u64),
    matcap_tex_key: (bool, usize, u64),
    cam_bytes: [u8; 256],
    rig_bytes: [u8; 528],
    mat_bytes: [u8; 96],
    width: u32,
    height: u32,
    vp_3d: (u32, u32, u32, u32),
    msaa_samples: u32,
}

#[derive(Clone, PartialEq, Eq)]
struct GuideCacheKey {
    asset_id: String,
    active_slot: u8,
    slot_worlds_bits: [[u32; 16]; MAX_SCENE_SLOTS],
    transform_mode: u32,
    active_transform_axis: Option<u8>,
    turntable_bits: [u32; 3],
    loomis_enabled: bool,
    loomis_offset_y_bits: u32,
    loomis_scale_bits: u32,
    grid_mode: u32,
    grid_opacity_bits: u32,
    cam_bits: [u32; 7],
    cam_ortho: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LightingBgKey {
    shadow_view_gen: u64,
    use_custom_hdri: bool,
    hdri_idx: usize,
    custom_hdri_gen: u64,
    use_custom_gobo: bool,
    gobo_idx: usize,
    custom_gobo_gen: u64,
    use_custom_matcap: bool,
    matcap_idx: usize,
    custom_matcap_gen: u64,
}

struct MeshBuffers {
    asset_id: String,
    vertex_buf: Buffer,
    index_buf: Buffer,
    vertex_count: usize,
    index_count: u32,
}

pub struct FormCoreEngine {
    device: Device,
    queue: Queue,
    tier: TierConfig,
    msaa_samples: u32,
    max_msaa_samples: u32,
    resolve_format: TextureFormat,

    camera_buf: Buffer,
    light_rig_buf: Buffer,
    material_buf: Buffer,
    slot_skinning_bufs: [Buffer; MAX_SCENE_SLOTS],
    slot_xform_bufs: [Buffer; MAX_SCENE_SLOTS],
    post_buf: Buffer,

    #[allow(dead_code)]
    ground_material_buf: Buffer,
    #[allow(dead_code)]
    identity_skin_buf: Buffer,
    #[allow(dead_code)]
    identity_xform_buf: Buffer,
    gizmo_front_buf: Buffer,
    gizmo_back_buf: Buffer,
    #[allow(dead_code)]
    guide_front_buf: Buffer,
    #[allow(dead_code)]
    guide_back_buf: Buffer,

    slot_scene_bgs: [BindGroup; MAX_SCENE_SLOTS],
    ground_scene_bg: BindGroup,
    lighting_tex_bgl: BindGroupLayout,
    ibl_views: [Option<(TextureView, TextureView)>; 4],
    custom_hdri_views: Option<(TextureView, TextureView)>,
    gobo_builtin_views: [Option<TextureView>; 5],
    custom_gobo_view: Option<TextureView>,
    matcap_builtin_views: [Option<TextureView>; 4],
    custom_matcap_view: Option<TextureView>,
    dummy_ref_view: TextureView,
    ref_photo_view: Option<TextureView>,
    ref_photo_dims: Option<(u32, u32)>,
    ref_tex_generation: u64,
    active_lighting_bg: Option<(LightingBgKey, BindGroup)>,

    gizmo_front_bg: BindGroup,
    gizmo_back_bg: BindGroup,
    guide_front_bg: BindGroup,
    guide_back_bg: BindGroup,

    shadow_view: TextureView,
    shadow_sampler: Sampler,
    sss_lut_view: TextureView,
    post_bgl: BindGroupLayout,
    linear_sampler: Sampler,
    hdri_sampler: Sampler,
    gobo_matcap_sampler: Sampler,

    forward_mod: ShaderModule,
    gizmo_mod: ShaderModule,
    forward_layout: PipelineLayout,
    gizmo_layout: PipelineLayout,
    guide_layout: PipelineLayout,

    shadow_pipeline: RenderPipeline,
    forward_pipeline: RenderPipeline,
    forward_pipeline_cw: RenderPipeline,
    gizmo_pipeline_front: RenderPipeline,
    gizmo_pipeline_back: RenderPipeline,
    guide_pipeline_front: RenderPipeline,
    guide_pipeline_back: RenderPipeline,
    resolve_pipeline: RenderPipeline,

    slot_cpu_meshes: [Option<Arc<FormMesh>>; MAX_SCENE_SLOTS],
    slot_meshes: [Option<MeshBuffers>; MAX_SCENE_SLOTS],
    slot_hand_rigs: [Option<Arc<HandRigSkeleton>>; MAX_SCENE_SLOTS],
    slot_generations: [u64; MAX_SCENE_SLOTS],
    shadow_view_generation: u64,
    custom_hdri_generation: u64,
    custom_gobo_generation: u64,
    custom_matcap_generation: u64,
    shadow_pass_version: u64,
    ground_mesh: MeshBuffers,
    blocker_mesh: Option<MeshBuffers>,
    blocker_key: Option<(i32, i32, i32)>,
    guide_vbuf: Option<(Buffer, usize)>,
    guide_vbuf_count: u32,
    active_transform_axis: Option<u8>,
    last_guide_key: Option<GuideCacheKey>,
    last_cam_u: Option<[u8; 256]>,
    last_rig_u: Option<[u8; 528]>,
    last_mat_u: Option<[u8; 96]>,
    last_post_u: Option<[u8; 128]>,
    last_slot_skinning: [Option<SkinningUniforms>; MAX_SCENE_SLOTS],
    last_slot_xform: [Option<[u8; 144]>; MAX_SCENE_SLOTS],
    last_shadow_key: Option<ShadowPassKey>,
    last_forward_key: Option<Box<ForwardPassKey>>,
    targets: Option<RenderTargets>,
    snapshot_targets: Option<RenderTargets>,
    #[cfg(not(target_arch = "wasm32"))]
    staging_buf: Option<(Buffer, u64)>,
}

impl FormCoreEngine {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless(config: HeadlessConfig) -> Result<Self, RenderError> {
        pollster::block_on(Self::new_headless_async(config))
    }

    pub async fn new_headless_async(config: HeadlessConfig) -> Result<Self, RenderError> {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let adapter = match Self::request_best_adapter(&instance, config).await {
            Ok(a) => a,
            Err(first_err) if !config.force_fallback_adapter => {
                let mut fallback = config;
                fallback.force_fallback_adapter = true;
                Self::request_best_adapter(&instance, fallback)
                    .await
                    .map_err(|e| RenderError::NoAdapter(format!("{first_err}; fallback: {e}")))?
            }
            Err(e) => return Err(RenderError::NoAdapter(e)),
        };

        let mut tier = probe_adapter_tier(&adapter, config.profile, config.force_tier2);
        let max_dim = adapter.limits().max_texture_dimension_2d.max(256);
        if let Some(shadow_override) = config.shadow_map_size_override {
            tier.shadow_map_size = shadow_override.clamp(256, max_dim);
        }
        let limits = Limits::downlevel_defaults().using_resolution(adapter.limits());
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor {
                label: Some("formcore-device"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                default_queue: Default::default(),
                experimental_features: Default::default(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                trace: Default::default(),
            })
            .await
            .map_err(|e| RenderError::DeviceInit(e.to_string()))?;

        let supports_4x_color = |fmt: TextureFormat| -> bool {
            let flags = adapter.get_texture_format_features(fmt).flags;
            flags.contains(
                TextureFormatFeatureFlags::MULTISAMPLE_X4
                    | TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE,
            )
        };
        let depth_4x = adapter
            .get_texture_format_features(TextureFormat::Depth32Float)
            .flags
            .contains(TextureFormatFeatureFlags::MULTISAMPLE_X4);
        let max_msaa_samples = if depth_4x
            && supports_4x_color(tier.hdr_format)
            && supports_4x_color(TextureFormat::Rgba8Unorm)
        {
            4
        } else {
            1
        };
        let msaa_samples = if config.msaa_enabled == Some(false) {
            1
        } else {
            max_msaa_samples
        };

        let mut engine = Self::from_device_with_msaa(
            device,
            queue,
            tier,
            TextureFormat::Rgba8Unorm,
            msaa_samples,
        )?;
        engine.max_msaa_samples = max_msaa_samples;
        Ok(engine)
    }

    /// Creates a `FormCoreEngine` targeting a pre-existing `wgpu::Device`/`Queue` and swapchain format
    /// (used by WASM WebGPU and Android JNI surface shells).
    pub fn from_surface_device(
        device: Device,
        queue: Queue,
        tier: TierConfig,
        surface_format: TextureFormat,
    ) -> Result<Self, RenderError> {
        Self::from_device_with_msaa(device, queue, tier, surface_format, 1)
    }

    async fn request_best_adapter(
        instance: &Instance,
        config: HeadlessConfig,
    ) -> Result<Adapter, String> {
        instance
            .request_adapter(&RequestAdapterOptions {
                power_preference: PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: config.force_fallback_adapter,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| e.to_string())
    }

    fn from_device_with_msaa(
        device: Device,
        queue: Queue,
        tier: TierConfig,
        resolve_format: TextureFormat,
        msaa_samples: u32,
    ) -> Result<Self, RenderError> {
        let create_uniform_buf = |label: &str, size: usize| -> Buffer {
            device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };

        let camera_buf = create_uniform_buf("camera-uniforms", std::mem::size_of::<CameraUniforms>());
        let light_rig_buf =
            create_uniform_buf("light-rig-uniforms", std::mem::size_of::<LightRigUniforms>());
        let material_buf =
            create_uniform_buf("material-uniforms", std::mem::size_of::<MaterialUniforms>());
        let slot_skinning_bufs: [Buffer; MAX_SCENE_SLOTS] = std::array::from_fn(|i| {
            create_uniform_buf(
                &format!("slot-skinning-uniforms-{i}"),
                std::mem::size_of::<SkinningUniforms>(),
            )
        });
        let slot_xform_bufs: [Buffer; MAX_SCENE_SLOTS] = std::array::from_fn(|i| {
            create_uniform_buf(
                &format!("slot-xform-uniforms-{i}"),
                std::mem::size_of::<SlotTransformUniforms>(),
            )
        });
        let post_buf = create_uniform_buf(
            "post-process-uniforms",
            std::mem::size_of::<PostProcessUniforms>(),
        );
        let ground_material_buf = create_uniform_buf(
            "ground-material-uniforms",
            std::mem::size_of::<MaterialUniforms>(),
        );
        let identity_skin_buf = create_uniform_buf(
            "identity-skinning-uniforms",
            std::mem::size_of::<SkinningUniforms>(),
        );
        let identity_xform_buf = create_uniform_buf(
            "identity-xform-uniforms",
            std::mem::size_of::<SlotTransformUniforms>(),
        );
        let gizmo_front_buf = create_uniform_buf(
            "gizmo-front-uniforms",
            std::mem::size_of::<GizmoUniforms>(),
        );
        let gizmo_back_buf = create_uniform_buf(
            "gizmo-back-uniforms",
            std::mem::size_of::<GizmoUniforms>(),
        );
        let guide_front_buf = create_uniform_buf(
            "guide-front-uniforms",
            std::mem::size_of::<GuideUniforms>(),
        );
        let guide_back_buf = create_uniform_buf(
            "guide-back-uniforms",
            std::mem::size_of::<GuideUniforms>(),
        );
        let guide_front_u = GuideUniforms {
            guide_meta: [GUIDE_PASS_FRONT, 0, 0, 0],
            guide_params: [1.0, 1.0, 0.00025, 0.0],
        };
        let guide_back_u = GuideUniforms {
            guide_meta: [GUIDE_PASS_BACK, 0, 0, 0],
            guide_params: [1.0, 1.0, 0.00025, 0.0],
        };
        queue.write_buffer(&guide_front_buf, 0, bytes_of(&guide_front_u));
        queue.write_buffer(&guide_back_buf, 0, bytes_of(&guide_back_u));

        let ground_mat = MaterialUniforms {
            base_color_roughness: [0.09, 0.095, 0.105, 0.92],
            surface_params: [0.0, 0.0, 1.0, 0.0],
            sss_scatter_color: [0.0, 0.0, 0.0, 2.0],
            material_flags: [MATERIAL_PRESET_MATTE_CLAY, 0, 0, MATERIAL_FLAG_GROUND_PLANE],
            params0: [0.0; 4],
            params1: [0.0; 4],
        };
        queue.write_buffer(&ground_material_buf, 0, bytes_of(&ground_mat));
        let identity_skin = SkinningUniforms::default();
        queue.write_buffer(&identity_skin_buf, 0, bytes_of(&identity_skin));
        let identity_xform = SlotTransformUniforms::default();
        queue.write_buffer(&identity_xform_buf, 0, bytes_of(&identity_xform));
        for buf in &slot_skinning_bufs {
            queue.write_buffer(buf, 0, bytes_of(&identity_skin));
        }
        for buf in &slot_xform_bufs {
            queue.write_buffer(buf, 0, bytes_of(&identity_xform));
        }

        let scene_bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("scene-bgl"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX_FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::VERTEX_FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 3,
                    visibility: ShaderStages::VERTEX,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 4,
                    visibility: ShaderStages::VERTEX_FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let slot_scene_bgs: [BindGroup; MAX_SCENE_SLOTS] = std::array::from_fn(|i| {
            device.create_bind_group(&BindGroupDescriptor {
                label: Some(&format!("slot-scene-bg-{i}")),
                layout: &scene_bgl,
                entries: &[
                    BindGroupEntry {
                        binding: 0,
                        resource: camera_buf.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: light_rig_buf.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 2,
                        resource: material_buf.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 3,
                        resource: slot_skinning_bufs[i].as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 4,
                        resource: slot_xform_bufs[i].as_entire_binding(),
                    },
                ],
            })
        });

        let ground_scene_bg = device.create_bind_group(&BindGroupDescriptor {
            label: Some("ground-scene-bg"),
            layout: &scene_bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: camera_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: light_rig_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: ground_material_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: identity_skin_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: identity_xform_buf.as_entire_binding(),
                },
            ],
        });

        let gizmo_bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("gizmo-bgl"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX_FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::VERTEX_FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let gizmo_front_bg = device.create_bind_group(&BindGroupDescriptor {
            label: Some("gizmo-front-bg"),
            layout: &gizmo_bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: camera_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: gizmo_front_buf.as_entire_binding(),
                },
            ],
        });
        let gizmo_back_bg = device.create_bind_group(&BindGroupDescriptor {
            label: Some("gizmo-back-bg"),
            layout: &gizmo_bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: camera_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: gizmo_back_buf.as_entire_binding(),
                },
            ],
        });

        let guide_bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("guide-bgl"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::VERTEX_FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::VERTEX_FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let guide_front_bg = device.create_bind_group(&BindGroupDescriptor {
            label: Some("guide-front-bg"),
            layout: &guide_bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: camera_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: guide_front_buf.as_entire_binding(),
                },
            ],
        });
        let guide_back_bg = device.create_bind_group(&BindGroupDescriptor {
            label: Some("guide-back-bg"),
            layout: &guide_bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: camera_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: guide_back_buf.as_entire_binding(),
                },
            ],
        });

        let lighting_tex_bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("lighting-tex-bgl"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Depth,
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Comparison),
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 3,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 4,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 5,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 6,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 7,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 8,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 9,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let post_bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("post-bgl"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 3,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 4,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 5,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let shadow_sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("shadow-compare-sampler"),
            compare: Some(CompareFunction::LessEqual),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });

        let linear_sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("linear-sampler"),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..Default::default()
        });

        let hdri_sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("hdri-equirect-sampler"),
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..Default::default()
        });

        let gobo_matcap_sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("gobo-matcap-sampler"),
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..Default::default()
        });

        let shadow_tex = device.create_texture(&TextureDescriptor {
            label: Some("key-shadow-map"),
            size: Extent3d {
                width: tier.shadow_map_size,
                height: tier.shadow_map_size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Depth32Float,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let shadow_view = shadow_tex.create_view(&TextureViewDescriptor::default());

        // Upload Penner 2D Skin SSS LUT
        let sss_lut_bytes = cached_penner_sss_lut();
        let sss_lut_tex = device.create_texture(&TextureDescriptor {
            label: Some("penner-sss-lut"),
            size: Extent3d {
                width: SSS_LUT_WIDTH,
                height: SSS_LUT_HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &sss_lut_tex,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            sss_lut_bytes,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SSS_LUT_WIDTH * 4),
                rows_per_image: Some(SSS_LUT_HEIGHT),
            },
            Extent3d {
                width: SSS_LUT_WIDTH,
                height: SSS_LUT_HEIGHT,
                depth_or_array_layers: 1,
            },
        );
        let sss_lut_view = sss_lut_tex.create_view(&TextureViewDescriptor::default());

        let dummy_ref_tex = device.create_texture(&TextureDescriptor {
            label: Some("dummy-ref-photo"),
            size: Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &dummy_ref_tex,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            &[128_u8, 128, 128, 255],
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let dummy_ref_view = dummy_ref_tex.create_view(&TextureViewDescriptor::default());

        // Built-in studio HDRIs, Gobos, and MatCaps are generated & uploaded lazily on first use.
        let ibl_views: [Option<(TextureView, TextureView)>; 4] = [None, None, None, None];
        let gobo_builtin_views: [Option<TextureView>; 5] = [None, None, None, None, None];
        let matcap_builtin_views: [Option<TextureView>; 4] = [None, None, None, None];

        // Shaders & Pipelines
        let shadow_mod = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("shadow.wgsl"),
            source: ShaderSource::Wgsl(SHADOW_WGSL.into()),
        });
        let forward_mod = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("forward_pbr.wgsl"),
            source: ShaderSource::Wgsl(FORWARD_PBR_WGSL.into()),
        });
        let resolve_mod = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("resolve_post.wgsl"),
            source: ShaderSource::Wgsl(RESOLVE_POST_WGSL.into()),
        });
        let gizmo_mod = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("gizmo_lights.wgsl"),
            source: ShaderSource::Wgsl(GIZMO_LIGHTS_WGSL.into()),
        });

        let shadow_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("shadow-pipeline-layout"),
            bind_group_layouts: &[Some(&scene_bgl)],
            immediate_size: 0,
        });
        let shadow_pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("shadow-pipeline"),
            layout: Some(&shadow_layout),
            vertex: VertexState {
                module: &shadow_mod,
                entry_point: Some("vs_shadow"),
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[Some(FormVertex::desc())],
            },
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: StencilState::default(),
                bias: DepthBiasState {
                    constant: 2,
                    slope_scale: 1.75,
                    clamp: 0.01,
                },
            }),
            multisample: MultisampleState::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });

        let scene_msaa = MultisampleState {
            count: msaa_samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        };

        let forward_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("forward-pipeline-layout"),
            bind_group_layouts: &[Some(&scene_bgl), Some(&lighting_tex_bgl)],
            immediate_size: 0,
        });
        let make_forward_pipeline = |label: &str, front_face: FrontFace| -> RenderPipeline {
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&forward_layout),
                vertex: VertexState {
                    module: &forward_mod,
                    entry_point: Some("vs_main"),
                    compilation_options: PipelineCompilationOptions::default(),
                    buffers: &[Some(FormVertex::desc())],
                },
                primitive: PrimitiveState {
                    topology: PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face,
                    cull_mode: Some(Face::Back),
                    unclipped_depth: false,
                    polygon_mode: PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: Some(DepthStencilState {
                    format: TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(CompareFunction::LessEqual),
                    stencil: StencilState::default(),
                    bias: DepthBiasState::default(),
                }),
                multisample: scene_msaa,
                fragment: Some(FragmentState {
                    module: &forward_mod,
                    entry_point: Some("fs_main"),
                    compilation_options: PipelineCompilationOptions::default(),
                    targets: &[
                        Some(ColorTargetState {
                            format: tier.hdr_format,
                            blend: None,
                            write_mask: ColorWrites::ALL,
                        }),
                        Some(ColorTargetState {
                            format: TextureFormat::Rgba8Unorm,
                            blend: None,
                            write_mask: ColorWrites::ALL,
                        }),
                    ],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let forward_pipeline = make_forward_pipeline("forward-pbr-pipeline", FrontFace::Ccw);
        let forward_pipeline_cw = make_forward_pipeline("forward-pbr-pipeline-cw", FrontFace::Cw);

        let resolve_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("resolve-pipeline-layout"),
            bind_group_layouts: &[Some(&post_bgl)],
            immediate_size: 0,
        });
        let resolve_pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("resolve-post-pipeline"),
            layout: Some(&resolve_layout),
            vertex: VertexState {
                module: &resolve_mod,
                entry_point: Some("vs_fullscreen"),
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module: &resolve_mod,
                entry_point: Some("fs_resolve"),
                compilation_options: PipelineCompilationOptions::default(),
                targets: &[Some(ColorTargetState {
                    format: resolve_format,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let gizmo_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("gizmo-pipeline-layout"),
            bind_group_layouts: &[Some(&gizmo_bgl)],
            immediate_size: 0,
        });
        let make_gizmo_pipeline = |label: &str, compare: CompareFunction| -> RenderPipeline {
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&gizmo_layout),
                vertex: VertexState {
                    module: &gizmo_mod,
                    entry_point: Some("vs_gizmo"),
                    compilation_options: PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: PrimitiveState {
                    topology: PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: FrontFace::Ccw,
                    cull_mode: None,
                    unclipped_depth: false,
                    polygon_mode: PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: Some(DepthStencilState {
                    format: TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(compare),
                    stencil: StencilState::default(),
                    bias: DepthBiasState::default(),
                }),
                multisample: scene_msaa,
                fragment: Some(FragmentState {
                    module: &gizmo_mod,
                    entry_point: Some("fs_gizmo"),
                    compilation_options: PipelineCompilationOptions::default(),
                    targets: &[Some(ColorTargetState {
                        format: TextureFormat::Rgba8Unorm,
                        blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let gizmo_pipeline_front = make_gizmo_pipeline("gizmo-front-pipeline", CompareFunction::LessEqual);
        let gizmo_pipeline_back = make_gizmo_pipeline("gizmo-back-pipeline", CompareFunction::Greater);

        let guide_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("guide-pipeline-layout"),
            bind_group_layouts: &[Some(&guide_bgl)],
            immediate_size: 0,
        });
        let make_guide_pipeline = |label: &str, compare: CompareFunction| -> RenderPipeline {
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&guide_layout),
                vertex: VertexState {
                    module: &gizmo_mod,
                    entry_point: Some("vs_guide"),
                    compilation_options: PipelineCompilationOptions::default(),
                    buffers: &[Some(GuideVertex::desc())],
                },
                primitive: PrimitiveState {
                    topology: PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: FrontFace::Ccw,
                    cull_mode: None,
                    unclipped_depth: false,
                    polygon_mode: PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: Some(DepthStencilState {
                    format: TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(compare),
                    stencil: StencilState::default(),
                    bias: DepthBiasState::default(),
                }),
                multisample: scene_msaa,
                fragment: Some(FragmentState {
                    module: &gizmo_mod,
                    entry_point: Some("fs_guide"),
                    compilation_options: PipelineCompilationOptions::default(),
                    targets: &[Some(ColorTargetState {
                        format: TextureFormat::Rgba8Unorm,
                        blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let guide_pipeline_front = make_guide_pipeline("guide-front-pipeline", CompareFunction::LessEqual);
        let guide_pipeline_back = make_guide_pipeline("guide-back-pipeline", CompareFunction::Greater);

        let default_mesh = generate_procedural("proc_sphere")
            .ok_or_else(|| RenderError::AssetNotFound("proc_sphere".into()))?;
        let mesh = Self::upload_mesh(&device, &queue, &default_mesh)?;
        let ground_cpu = generate_ground_plane();
        let ground_mesh = Self::upload_mesh(&device, &queue, &ground_cpu)?;

        Ok(Self {
            device,
            queue,
            tier,
            msaa_samples,
            max_msaa_samples: msaa_samples,
            resolve_format,
            camera_buf,
            light_rig_buf,
            material_buf,
            slot_skinning_bufs,
            slot_xform_bufs,
            post_buf,
            ground_material_buf,
            identity_skin_buf,
            identity_xform_buf,
            gizmo_front_buf,
            gizmo_back_buf,
            guide_front_buf,
            guide_back_buf,
            slot_scene_bgs,
            ground_scene_bg,
            lighting_tex_bgl,
            ibl_views,
            custom_hdri_views: None,
            gobo_builtin_views,
            custom_gobo_view: None,
            matcap_builtin_views,
            custom_matcap_view: None,
            dummy_ref_view,
            ref_photo_view: None,
            ref_photo_dims: None,
            ref_tex_generation: 0,
            active_lighting_bg: None,
            gizmo_front_bg,
            gizmo_back_bg,
            guide_front_bg,
            guide_back_bg,
            shadow_view,
            shadow_sampler,
            sss_lut_view,
            post_bgl,
            linear_sampler,
            hdri_sampler,
            gobo_matcap_sampler,
            forward_mod,
            gizmo_mod,
            forward_layout,
            gizmo_layout,
            guide_layout,
            shadow_pipeline,
            forward_pipeline,
            forward_pipeline_cw,
            gizmo_pipeline_front,
            gizmo_pipeline_back,
            guide_pipeline_front,
            guide_pipeline_back,
            resolve_pipeline,
            slot_cpu_meshes: [Some(Arc::new(default_mesh)), None, None, None],
            slot_meshes: [Some(mesh), None, None, None],
            slot_hand_rigs: [None, None, None, None],
            slot_generations: [1, 0, 0, 0],
            shadow_view_generation: 1,
            custom_hdri_generation: 0,
            custom_gobo_generation: 0,
            custom_matcap_generation: 0,
            shadow_pass_version: 0,
            ground_mesh,
            blocker_mesh: None,
            blocker_key: None,
            guide_vbuf: None,
            guide_vbuf_count: 0,
            active_transform_axis: None,
            last_guide_key: None,
            last_cam_u: None,
            last_rig_u: None,
            last_mat_u: None,
            last_post_u: None,
            last_slot_skinning: [None, None, None, None],
            last_slot_xform: [None, None, None, None],
            last_shadow_key: None,
            last_forward_key: None,
            targets: None,
            snapshot_targets: None,
            #[cfg(not(target_arch = "wasm32"))]
            staging_buf: None,
        })
    }

    fn upload_mip_chain_texture(
        device: &Device,
        queue: &Queue,
        label: &str,
        format: TextureFormat,
        chain: &CpuTextureMipChain,
    ) -> Result<TextureView, RenderError> {
        let base = chain.mips.first().ok_or(RenderError::InvalidDimensions)?;
        let tex = device.create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d {
                width: base.width,
                height: base.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: chain.mips.len() as u32,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (mip_idx, mip) in chain.mips.iter().enumerate() {
            queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: mip_idx as u32,
                    origin: Origin3d::ZERO,
                    aspect: TextureAspect::All,
                },
                &mip.rgba8,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(mip.width * 4),
                    rows_per_image: Some(mip.height),
                },
                Extent3d {
                    width: mip.width,
                    height: mip.height,
                    depth_or_array_layers: 1,
                },
            );
        }
        Ok(tex.create_view(&TextureViewDescriptor::default()))
    }

    fn ensure_procedural_ibl_views(&mut self, idx: usize) {
        let slot = idx.min(3);
        if self.ibl_views[slot].is_some() {
            return;
        }
        let (ibl_w, ibl_h) = self.tier.ibl_resolution;
        let ibl = cached_procedural_ibl(slot as u32, ibl_w, ibl_h);
        let views = Self::upload_ibl_textures(
            &self.device,
            &self.queue,
            self.tier.hdr_format,
            &format!("procedural-hdri-{slot}"),
            &ibl,
        );
        self.ibl_views[slot] = Some(views);
    }

    fn ensure_builtin_gobo_view(&mut self, idx: usize) {
        let slot = idx.min(4);
        if self.gobo_builtin_views[slot].is_some() {
            return;
        }
        let mode = GoboMode::from_u32(slot as u32).unwrap_or(GoboMode::Off);
        let chain = cached_builtin_gobo(mode);
        let view = Self::upload_mip_chain_texture(
            &self.device,
            &self.queue,
            &format!("builtin-gobo-{slot}"),
            TextureFormat::Rgba8Unorm,
            &chain,
        )
        .expect("builtin gobo upload");
        self.gobo_builtin_views[slot] = Some(view);
    }

    fn ensure_builtin_matcap_view(&mut self, idx: usize) {
        let slot = idx.min(3);
        if self.matcap_builtin_views[slot].is_some() {
            return;
        }
        let chain = cached_builtin_matcap(slot as u32);
        let view = Self::upload_mip_chain_texture(
            &self.device,
            &self.queue,
            &format!("builtin-matcap-{slot}"),
            TextureFormat::Rgba8UnormSrgb,
            &chain,
        )
        .expect("builtin matcap upload");
        self.matcap_builtin_views[slot] = Some(view);
    }

    fn resolve_lighting_keys(&self, state: &HeliodonState) -> LightingBgKey {
        let use_custom_hdri =
            matches!(state.lighting.hdri.source, HdriSource::Custom) && self.custom_hdri_views.is_some();
        let hdri_idx = if use_custom_hdri {
            0
        } else {
            (state.lighting.hdri.source.index() as usize).min(3)
        };
        let use_custom_gobo =
            matches!(state.lighting.gobo_mode, GoboMode::Custom) && self.custom_gobo_view.is_some();
        let gobo_idx =
            if use_custom_gobo || matches!(state.lighting.gobo_mode, GoboMode::Custom) {
                0
            } else {
                (state.lighting.gobo_mode.gpu_code() as usize).min(4)
            };
        let use_custom_matcap =
            state.material.matcap_preset_id == 4 && self.custom_matcap_view.is_some();
        let matcap_idx = if use_custom_matcap {
            0
        } else {
            (state.material.matcap_preset_id as usize).min(3)
        };
        LightingBgKey {
            shadow_view_gen: self.shadow_view_generation,
            use_custom_hdri,
            hdri_idx,
            custom_hdri_gen: if use_custom_hdri {
                self.custom_hdri_generation
            } else {
                0
            },
            use_custom_gobo,
            gobo_idx,
            custom_gobo_gen: if use_custom_gobo {
                self.custom_gobo_generation
            } else {
                0
            },
            use_custom_matcap,
            matcap_idx,
            custom_matcap_gen: if use_custom_matcap {
                self.custom_matcap_generation
            } else {
                0
            },
        }
    }

    fn ensure_lighting_bind_group(&mut self, key: LightingBgKey) -> &BindGroup {
        if let Some((cached_key, _)) = self.active_lighting_bg {
            if cached_key == key {
                return &self.active_lighting_bg.as_ref().expect("active_lighting_bg").1;
            }
        }
        if !key.use_custom_hdri {
            self.ensure_procedural_ibl_views(key.hdri_idx);
        }
        if !key.use_custom_gobo {
            self.ensure_builtin_gobo_view(key.gobo_idx);
        }
        if !key.use_custom_matcap {
            self.ensure_builtin_matcap_view(key.matcap_idx);
        }

        let (hdri_view, irrad_view) = if key.use_custom_hdri {
            self.custom_hdri_views
                .as_ref()
                .expect("custom_hdri_views populated")
        } else {
            self.ibl_views[key.hdri_idx]
                .as_ref()
                .expect("ibl_views populated")
        };
        let gobo_view = if key.use_custom_gobo {
            self.custom_gobo_view
                .as_ref()
                .expect("custom_gobo_view populated")
        } else {
            self.gobo_builtin_views[key.gobo_idx]
                .as_ref()
                .expect("gobo_builtin_views populated")
        };
        let matcap_view = if key.use_custom_matcap {
            self.custom_matcap_view
                .as_ref()
                .expect("custom_matcap_view populated")
        } else {
            self.matcap_builtin_views[key.matcap_idx]
                .as_ref()
                .expect("matcap_builtin_views populated")
        };

        let bg = self.device.create_bind_group(&BindGroupDescriptor {
            label: Some("lighting-tex-bg"),
            layout: &self.lighting_tex_bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&self.shadow_view),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(&self.shadow_sampler),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureView(hdri_view),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::TextureView(&self.sss_lut_view),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: BindingResource::Sampler(&self.linear_sampler),
                },
                BindGroupEntry {
                    binding: 5,
                    resource: BindingResource::TextureView(irrad_view),
                },
                BindGroupEntry {
                    binding: 6,
                    resource: BindingResource::Sampler(&self.hdri_sampler),
                },
                BindGroupEntry {
                    binding: 7,
                    resource: BindingResource::TextureView(gobo_view),
                },
                BindGroupEntry {
                    binding: 8,
                    resource: BindingResource::TextureView(matcap_view),
                },
                BindGroupEntry {
                    binding: 9,
                    resource: BindingResource::Sampler(&self.gobo_matcap_sampler),
                },
            ],
        });
        self.active_lighting_bg = Some((key, bg));
        &self.active_lighting_bg.as_ref().expect("active_lighting_bg").1
    }

    fn upload_ibl_textures(
        device: &Device,
        queue: &Queue,
        hdr_format: TextureFormat,
        label: &str,
        ibl: &PrefilteredIbl,
    ) -> (TextureView, TextureView) {
        let bytes_per_px = match hdr_format {
            TextureFormat::Rgba16Float => 8_u32,
            _ => 4_u32,
        };
        let base_mip = &ibl.spec_mips[0];
        let spec_tex = device.create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d {
                width: base_mip.width,
                height: base_mip.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: ibl.spec_mips.len() as u32,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: hdr_format,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (mip_idx, mip) in ibl.spec_mips.iter().enumerate() {
            let packed = match hdr_format {
                TextureFormat::Rgba16Float => pack_hdr_rgba16f(&mip.pixels),
                _ => pack_hdr_rgba8_tier2(&mip.pixels),
            };
            queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &spec_tex,
                    mip_level: mip_idx as u32,
                    origin: Origin3d::ZERO,
                    aspect: TextureAspect::All,
                },
                &packed,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(mip.width * bytes_per_px),
                    rows_per_image: Some(mip.height),
                },
                Extent3d {
                    width: mip.width,
                    height: mip.height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let spec_view = spec_tex.create_view(&TextureViewDescriptor::default());

        let irrad_packed = match hdr_format {
            TextureFormat::Rgba16Float => pack_hdr_rgba16f(&ibl.irrad_pixels),
            _ => pack_hdr_rgba8_tier2(&ibl.irrad_pixels),
        };
        let irrad_tex = device.create_texture(&TextureDescriptor {
            label: Some(&format!("{label}-irradiance")),
            size: Extent3d {
                width: ibl.irrad_width,
                height: ibl.irrad_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: hdr_format,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &irrad_tex,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            &irrad_packed,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ibl.irrad_width * bytes_per_px),
                rows_per_image: Some(ibl.irrad_height),
            },
            Extent3d {
                width: ibl.irrad_width,
                height: ibl.irrad_height,
                depth_or_array_layers: 1,
            },
        );
        let irrad_view = irrad_tex.create_view(&TextureViewDescriptor::default());
        (spec_view, irrad_view)
    }

    /// Uploads a parsed equirectangular linear-float HDRI for `HdriSource::Custom`.
    pub fn set_custom_hdri(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[[f32; 4]],
    ) -> Result<(), RenderError> {
        let max_dim = self.max_texture_dimension_2d();
        if width == 0 || height == 0 || width > max_dim || height > max_dim {
            return Err(RenderError::InvalidDimensions);
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .ok_or(RenderError::InvalidDimensions)?;
        if pixels.len() != expected {
            return Err(RenderError::InvalidDimensions);
        }
        let (max_w, max_h) = self.tier.ibl_resolution;
        let ibl = build_prefiltered_ibl(width, height, pixels, max_w, max_h);
        let (custom_view, irrad_view) = Self::upload_ibl_textures(
            &self.device,
            &self.queue,
            self.tier.hdr_format,
            "custom-hdri",
            &ibl,
        );
        self.custom_hdri_views = Some((custom_view, irrad_view));
        self.active_lighting_bg = None;
        self.custom_hdri_generation = self.custom_hdri_generation.saturating_add(1);
        self.last_forward_key = None;
        Ok(())
    }

    /// Uploads a pre-built CPU 2x2 box-filter mipmap chain as the custom Gobo mask (`GoboMode::Custom`).
    pub fn set_custom_gobo_mips(&mut self, chain: &CpuTextureMipChain) -> Result<(), RenderError> {
        let max_dim = self.max_texture_dimension_2d();
        let base = chain.mips.first().ok_or(RenderError::InvalidDimensions)?;
        if base.width > max_dim || base.height > max_dim {
            return Err(RenderError::InvalidDimensions);
        }
        let view = Self::upload_mip_chain_texture(
            &self.device,
            &self.queue,
            "custom-gobo",
            TextureFormat::Rgba8Unorm,
            chain,
        )?;
        self.custom_gobo_view = Some(view);
        self.custom_gobo_generation = self.custom_gobo_generation.saturating_add(1);
        self.active_lighting_bg = None;
        self.last_forward_key = None;
        Ok(())
    }

    /// Decodes a custom Gobo PNG mask, generates CPU 2x2 box-filter mipmaps, and uploads it.
    pub fn set_custom_gobo_png(&mut self, png_bytes: &[u8]) -> Result<(), RenderError> {
        let chain = build_gobo_mip_chain_from_png(png_bytes).map_err(RenderError::PngEncode)?;
        self.set_custom_gobo_mips(&chain)
    }

    pub fn clear_custom_gobo(&mut self) {
        self.custom_gobo_view = None;
        self.custom_gobo_generation = self.custom_gobo_generation.saturating_add(1);
        self.active_lighting_bg = None;
        self.last_forward_key = None;
    }

    /// Uploads a pre-built CPU 2x2 box-filter mipmap chain as the custom MatCap sphere (`matcap_preset_id == 4`).
    pub fn set_custom_matcap_mips(&mut self, chain: &CpuTextureMipChain) -> Result<(), RenderError> {
        let max_dim = self.max_texture_dimension_2d();
        let base = chain.mips.first().ok_or(RenderError::InvalidDimensions)?;
        if base.width > max_dim || base.height > max_dim {
            return Err(RenderError::InvalidDimensions);
        }
        let view = Self::upload_mip_chain_texture(
            &self.device,
            &self.queue,
            "custom-matcap",
            TextureFormat::Rgba8UnormSrgb,
            chain,
        )?;
        self.custom_matcap_view = Some(view);
        self.custom_matcap_generation = self.custom_matcap_generation.saturating_add(1);
        self.active_lighting_bg = None;
        self.last_forward_key = None;
        Ok(())
    }

    /// Decodes a custom MatCap PNG sphere image, generates CPU 2x2 box-filter mipmaps, and uploads it.
    pub fn set_custom_matcap_png(&mut self, png_bytes: &[u8]) -> Result<(), RenderError> {
        let chain = build_matcap_mip_chain_from_png(png_bytes).map_err(RenderError::PngEncode)?;
        self.set_custom_matcap_mips(&chain)
    }

    pub fn clear_custom_matcap(&mut self) {
        self.custom_matcap_view = None;
        self.custom_matcap_generation = self.custom_matcap_generation.saturating_add(1);
        self.active_lighting_bg = None;
        self.last_forward_key = None;
    }

    /// Uploads an sRGB RGBA8 reference photo texture (downscaling any side > 2048px cleanly).
    pub fn load_ref_photo_rgba8(
        &mut self,
        width: u32,
        height: u32,
        rgba8: &[u8],
    ) -> Result<(u32, u32), RenderError> {
        let max_dim = self.max_texture_dimension_2d().clamp(64, 2048);
        let (w, h, scaled) = prepare_ref_photo_rgba8(width, height, rgba8)
            .and_then(|(w0, h0, buf)| {
                if w0 > max_dim || h0 > max_dim {
                    crate::textures::downscale_rgba8_max_dim(&buf, w0, h0, max_dim)
                } else {
                    Ok((w0, h0, buf))
                }
            })
            .map_err(RenderError::PngEncode)?;
        let tex = self.device.create_texture(&TextureDescriptor {
            label: Some("ref-photo-srgb"),
            size: Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.queue.write_texture(
            TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            &scaled,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.ref_photo_view = Some(tex.create_view(&TextureViewDescriptor::default()));
        self.ref_photo_dims = Some((w, h));
        self.ref_tex_generation = self.ref_tex_generation.saturating_add(1);
        Ok((w, h))
    }

    /// Decodes PNG bytes and uploads the reference photo GPU texture (downscaling > 2048px).
    pub fn load_ref_photo_png(&mut self, png_bytes: &[u8]) -> Result<(u32, u32), RenderError> {
        let (w, h, rgba) = decode_ref_photo_png(png_bytes).map_err(RenderError::PngEncode)?;
        self.load_ref_photo_rgba8(w, h, &rgba)
    }

    /// Clears the GPU reference photo texture and bumps `ref_tex_generation` so `post_bg` refreshes.
    pub fn clear_ref_photo(&mut self) {
        self.ref_photo_view = None;
        self.ref_photo_dims = None;
        self.ref_tex_generation = self.ref_tex_generation.saturating_add(1);
    }

    pub fn has_ref_photo(&self) -> bool {
        self.ref_photo_view.is_some()
    }

    pub fn ref_photo_dimensions(&self) -> Option<(u32, u32)> {
        self.ref_photo_dims
    }

    pub fn set_quality_settings(
        &mut self,
        msaa_enabled: bool,
        shadow_map_size_override: Option<u32>,
    ) {
        let target_msaa = if msaa_enabled { self.max_msaa_samples } else { 1 };
        let max_dim = self.max_texture_dimension_2d().max(256);
        let target_shadow = shadow_map_size_override
            .map(|s| s.clamp(256, max_dim))
            .unwrap_or(self.tier.shadow_map_size);

        if target_msaa != self.msaa_samples {
            self.msaa_samples = target_msaa;
            let scene_msaa = MultisampleState {
                count: target_msaa,
                mask: !0,
                alpha_to_coverage_enabled: false,
            };
            let make_forward = |label: &str, front_face: FrontFace| -> RenderPipeline {
                self.device.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&self.forward_layout),
                    vertex: VertexState {
                        module: &self.forward_mod,
                        entry_point: Some("vs_main"),
                        compilation_options: PipelineCompilationOptions::default(),
                        buffers: &[Some(FormVertex::desc())],
                    },
                    primitive: PrimitiveState {
                        topology: PrimitiveTopology::TriangleList,
                        strip_index_format: None,
                        front_face,
                        cull_mode: Some(Face::Back),
                        unclipped_depth: false,
                        polygon_mode: PolygonMode::Fill,
                        conservative: false,
                    },
                    depth_stencil: Some(DepthStencilState {
                        format: TextureFormat::Depth32Float,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(CompareFunction::LessEqual),
                        stencil: StencilState::default(),
                        bias: DepthBiasState::default(),
                    }),
                    multisample: scene_msaa,
                    fragment: Some(FragmentState {
                        module: &self.forward_mod,
                        entry_point: Some("fs_main"),
                        compilation_options: PipelineCompilationOptions::default(),
                        targets: &[
                            Some(ColorTargetState {
                                format: self.tier.hdr_format,
                                blend: None,
                                write_mask: ColorWrites::ALL,
                            }),
                            Some(ColorTargetState {
                                format: TextureFormat::Rgba8Unorm,
                                blend: None,
                                write_mask: ColorWrites::ALL,
                            }),
                        ],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
            self.forward_pipeline = make_forward("forward-pbr-pipeline", FrontFace::Ccw);
            self.forward_pipeline_cw = make_forward("forward-pbr-pipeline-cw", FrontFace::Cw);

            let make_gizmo = |label: &str, compare: CompareFunction| -> RenderPipeline {
                self.device.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&self.gizmo_layout),
                    vertex: VertexState {
                        module: &self.gizmo_mod,
                        entry_point: Some("vs_gizmo"),
                        compilation_options: PipelineCompilationOptions::default(),
                        buffers: &[],
                    },
                    primitive: PrimitiveState {
                        topology: PrimitiveTopology::TriangleList,
                        strip_index_format: None,
                        front_face: FrontFace::Ccw,
                        cull_mode: None,
                        unclipped_depth: false,
                        polygon_mode: PolygonMode::Fill,
                        conservative: false,
                    },
                    depth_stencil: Some(DepthStencilState {
                        format: TextureFormat::Depth32Float,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(compare),
                        stencil: StencilState::default(),
                        bias: DepthBiasState::default(),
                    }),
                    multisample: scene_msaa,
                    fragment: Some(FragmentState {
                        module: &self.gizmo_mod,
                        entry_point: Some("fs_gizmo"),
                        compilation_options: PipelineCompilationOptions::default(),
                        targets: &[Some(ColorTargetState {
                            format: TextureFormat::Rgba8Unorm,
                            blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                            write_mask: ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
            self.gizmo_pipeline_front = make_gizmo("gizmo-front-pipeline", CompareFunction::LessEqual);
            self.gizmo_pipeline_back = make_gizmo("gizmo-back-pipeline", CompareFunction::Greater);

            let make_guide = |label: &str, compare: CompareFunction| -> RenderPipeline {
                self.device.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&self.guide_layout),
                    vertex: VertexState {
                        module: &self.gizmo_mod,
                        entry_point: Some("vs_guide"),
                        compilation_options: PipelineCompilationOptions::default(),
                        buffers: &[Some(GuideVertex::desc())],
                    },
                    primitive: PrimitiveState {
                        topology: PrimitiveTopology::TriangleList,
                        strip_index_format: None,
                        front_face: FrontFace::Ccw,
                        cull_mode: None,
                        unclipped_depth: false,
                        polygon_mode: PolygonMode::Fill,
                        conservative: false,
                    },
                    depth_stencil: Some(DepthStencilState {
                        format: TextureFormat::Depth32Float,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(compare),
                        stencil: StencilState::default(),
                        bias: DepthBiasState::default(),
                    }),
                    multisample: scene_msaa,
                    fragment: Some(FragmentState {
                        module: &self.gizmo_mod,
                        entry_point: Some("fs_guide"),
                        compilation_options: PipelineCompilationOptions::default(),
                        targets: &[Some(ColorTargetState {
                            format: TextureFormat::Rgba8Unorm,
                            blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                            write_mask: ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
            self.guide_pipeline_front = make_guide("guide-front-pipeline", CompareFunction::LessEqual);
            self.guide_pipeline_back = make_guide("guide-back-pipeline", CompareFunction::Greater);

            self.targets = None;
            self.snapshot_targets = None;
            self.last_forward_key = None;
        }

        if target_shadow != self.tier.shadow_map_size {
            self.tier.shadow_map_size = target_shadow;
            let shadow_tex = self.device.create_texture(&TextureDescriptor {
                label: Some("key-shadow-map"),
                size: Extent3d {
                    width: target_shadow,
                    height: target_shadow,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Depth32Float,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            self.shadow_view = shadow_tex.create_view(&TextureViewDescriptor::default());
            self.shadow_view_generation = self.shadow_view_generation.saturating_add(1);
            self.active_lighting_bg = None;
            self.last_shadow_key = None;
            self.last_forward_key = None;
        }
    }

    pub fn tier(&self) -> &TierConfig {
        &self.tier
    }

    pub fn max_texture_dimension_2d(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    pub fn loaded_asset_id(&self) -> &str {
        self.slot_meshes[0]
            .as_ref()
            .map(|m| m.asset_id.as_str())
            .unwrap_or("")
    }

    pub fn current_mesh(&self) -> &FormMesh {
        self.slot_cpu_meshes[0]
            .as_deref()
            .expect("slot 0 mesh initialized")
    }

    pub fn slot_cpu_mesh(&self, slot_idx: usize) -> Option<&FormMesh> {
        self.slot_cpu_meshes
            .get(slot_idx)
            .and_then(|o| o.as_deref())
    }

    pub fn slot_cpu_meshes(&self) -> [Option<&FormMesh>; MAX_SCENE_SLOTS] {
        std::array::from_fn(|i| self.slot_cpu_meshes[i].as_deref())
    }

    pub fn set_active_transform_axis(&mut self, axis: Option<u8>) {
        self.active_transform_axis = axis;
    }

    pub fn set_slot_hand_rig(&mut self, slot_idx: usize, rig: Option<Arc<HandRigSkeleton>>) {
        if slot_idx < MAX_SCENE_SLOTS {
            self.slot_hand_rigs[slot_idx] = rig;
            self.last_shadow_key = None;
            self.last_forward_key = None;
        }
    }

    pub fn clear_slot_mesh(&mut self, slot_idx: usize) {
        if slot_idx < MAX_SCENE_SLOTS {
            self.slot_meshes[slot_idx] = None;
            self.slot_cpu_meshes[slot_idx] = None;
            self.slot_hand_rigs[slot_idx] = None;
            self.slot_generations[slot_idx] = self.slot_generations[slot_idx].saturating_add(1);
            self.last_shadow_key = None;
            self.last_forward_key = None;
        }
    }

    pub fn set_slot_mesh(&mut self, slot_idx: usize, mesh: &FormMesh) -> Result<(), RenderError> {
        if slot_idx >= MAX_SCENE_SLOTS {
            return Err(RenderError::InvalidDimensions);
        }
        self.slot_meshes[slot_idx] = Some(Self::upload_mesh(&self.device, &self.queue, mesh)?);
        self.slot_cpu_meshes[slot_idx] = Some(Arc::new(mesh.clone()));
        self.slot_generations[slot_idx] = self.slot_generations[slot_idx].saturating_add(1);
        self.last_shadow_key = None;
        self.last_forward_key = None;
        Ok(())
    }

    pub fn set_slot_mesh_shared(
        &mut self,
        slot_idx: usize,
        mesh: Arc<FormMesh>,
    ) -> Result<(), RenderError> {
        if slot_idx >= MAX_SCENE_SLOTS {
            return Err(RenderError::InvalidDimensions);
        }
        if self.slot_cpu_meshes[slot_idx]
            .as_ref()
            .is_some_and(|cur| Arc::ptr_eq(cur, &mesh))
            && self.slot_meshes[slot_idx]
                .as_ref()
                .is_some_and(|m| m.asset_id == mesh.asset_id)
        {
            return Ok(());
        }
        self.slot_meshes[slot_idx] = Some(Self::upload_mesh(&self.device, &self.queue, &mesh)?);
        self.slot_cpu_meshes[slot_idx] = Some(mesh);
        self.slot_generations[slot_idx] = self.slot_generations[slot_idx].saturating_add(1);
        self.last_shadow_key = None;
        self.last_forward_key = None;
        Ok(())
    }

    pub fn set_mesh(&mut self, mesh: &FormMesh) -> Result<(), RenderError> {
        self.set_slot_mesh(0, mesh)
    }

    pub fn set_mesh_shared(&mut self, mesh: Arc<FormMesh>) -> Result<(), RenderError> {
        self.set_slot_mesh_shared(0, mesh)
    }

    fn upload_mesh(device: &Device, queue: &Queue, mesh: &FormMesh) -> Result<MeshBuffers, RenderError> {
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            return Err(RenderError::EmptyMesh);
        }
        let v_bytes = bytemuck::cast_slice(&mesh.vertices);
        let i_bytes = bytemuck::cast_slice(&mesh.indices);
        let vertex_buf = device.create_buffer(&BufferDescriptor {
            label: Some("mesh-vertex-buf"),
            size: v_bytes.len() as u64,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let index_buf = device.create_buffer(&BufferDescriptor {
            label: Some("mesh-index-buf"),
            size: i_bytes.len() as u64,
            usage: BufferUsages::INDEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&vertex_buf, 0, v_bytes);
        queue.write_buffer(&index_buf, 0, i_bytes);
        Ok(MeshBuffers {
            asset_id: mesh.asset_id.clone(),
            vertex_buf,
            index_buf,
            vertex_count: mesh.vertices.len(),
            index_count: mesh.indices.len() as u32,
        })
    }

    /// Computes world matrices for all enabled slots (resolving `Palm`/`Pinch` hand sockets).
    pub fn resolve_slot_world_matrices(
        &self,
        state: &HeliodonState,
    ) -> [Option<Mat4>; MAX_SCENE_SLOTS] {
        Self::resolve_slot_world_matrices_from_rigs(state, &self.slot_hand_rigs)
    }

    /// Pure CPU helper computing world matrices for all enabled slots given optional hand skeletons.
    pub fn resolve_slot_world_matrices_from_rigs(
        state: &HeliodonState,
        slot_hand_rigs: &[Option<Arc<HandRigSkeleton>>; MAX_SCENE_SLOTS],
    ) -> [Option<Mat4>; MAX_SCENE_SLOTS] {
        let slots = state.resolved_scene_slots();
        let mut worlds: [Option<Mat4>; MAX_SCENE_SLOTS] = [None; MAX_SCENE_SLOTS];
        let legacy_single = state.scene_slots.is_empty();
        let scene_tt = state.turntable_matrix();

        // Pass A: non-socketed slots
        for i in 0..MAX_SCENE_SLOTS {
            if !slots[i].enabled || slots[i].asset_id.is_empty() {
                continue;
            }
            if slots[i].attach_socket == HandSocketKind::None {
                worlds[i] = Some(if legacy_single && i == 0 {
                    scene_tt
                } else {
                    scene_tt * slots[i].local_trs_matrix()
                });
            }
        }

        // Pass B: hand-socketed prop slots
        for i in 0..MAX_SCENE_SLOTS {
            if !slots[i].enabled || slots[i].asset_id.is_empty() {
                continue;
            }
            let socket = slots[i].attach_socket;
            if socket == HandSocketKind::None {
                continue;
            }
            let host_idx = slots[i]
                .socket_host_slot
                .map(|h| h as usize)
                .filter(|&h| {
                    h < MAX_SCENE_SLOTS
                        && h != i
                        && slots[h].enabled
                        && slot_hand_rigs[h].is_some()
                })
                .or_else(|| {
                    (0..MAX_SCENE_SLOTS).find(|&h| {
                        h != i && slots[h].enabled && slot_hand_rigs[h].is_some()
                    })
                });
            if let (Some(h), Some(rig)) = (
                host_idx,
                host_idx.and_then(|h| slot_hand_rigs[h].as_ref()),
            ) {
                let host_world = worlds[h].unwrap_or_else(|| scene_tt * slots[h].local_trs_matrix());
                if let Some(socket_world) = compute_hand_socket_transform(
                    rig,
                    socket,
                    &state.asset.hand_pose,
                    host_world,
                ) {
                    let local_prop = prop_socket_local_transform(&slots[i].asset_id, socket);
                    worlds[i] = Some(socket_world * local_prop * slots[i].local_trs_matrix());
                    continue;
                }
            }
            worlds[i] = Some(scene_tt * slots[i].local_trs_matrix());
        }
        worlds
    }

    /// Releases transient offscreen render targets and staging buffers while keeping pipelines & mesh resident.
    pub fn release_transient_gpu_memory(&mut self) {
        self.targets = None;
        self.snapshot_targets = None;
        self.last_forward_key = None;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.staging_buf = None;
        }
        let _ = self.device.poll(wgpu::PollType::Poll);
    }

    pub fn load_procedural(&mut self, asset_id: &str) -> Result<(), RenderError> {
        let mesh = generate_procedural(asset_id)
            .ok_or_else(|| RenderError::AssetNotFound(asset_id.to_string()))?;
        self.set_mesh(&mesh)
    }

    fn build_render_targets(
        &self,
        width: u32,
        height: u32,
        need_resolve_tex: bool,
    ) -> RenderTargets {
        let size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let hdr_tex = self.device.create_texture(&TextureDescriptor {
            label: Some("hdr-offscreen"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: self.tier.hdr_format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let hdr_view = hdr_tex.create_view(&TextureViewDescriptor::default());

        let terminator_tex = self.device.create_texture(&TextureDescriptor {
            label: Some("terminator-mrt"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let terminator_view = terminator_tex.create_view(&TextureViewDescriptor::default());

        let gizmo_tex = self.device.create_texture(&TextureDescriptor {
            label: Some("gizmo-overlay"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let gizmo_view = gizmo_tex.create_view(&TextureViewDescriptor::default());

        let make_msaa_view = |label: &str, format: TextureFormat| -> Option<TextureView> {
            if self.msaa_samples <= 1 {
                return None;
            }
            let tex = self.device.create_texture(&TextureDescriptor {
                label: Some(label),
                size,
                mip_level_count: 1,
                sample_count: self.msaa_samples,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            Some(tex.create_view(&TextureViewDescriptor::default()))
        };

        let hdr_msaa_view = make_msaa_view("hdr-msaa", self.tier.hdr_format);
        let terminator_msaa_view = make_msaa_view("terminator-msaa", TextureFormat::Rgba8Unorm);
        let gizmo_msaa_view = make_msaa_view("gizmo-msaa", TextureFormat::Rgba8Unorm);

        let depth_tex = self.device.create_texture(&TextureDescriptor {
            label: Some("scene-depth"),
            size,
            mip_level_count: 1,
            sample_count: self.msaa_samples,
            dimension: TextureDimension::D2,
            format: TextureFormat::Depth32Float,
            usage: TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let depth_view = depth_tex.create_view(&TextureViewDescriptor::default());

        let resolve_tex = if need_resolve_tex {
            let tex = self.device.create_texture(&TextureDescriptor {
                label: Some("resolve-rgba8"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: self.resolve_format,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = tex.create_view(&TextureViewDescriptor::default());
            Some((tex, view))
        } else {
            None
        };

        let post_bg = self.create_post_bind_group(&hdr_view, &terminator_view, &gizmo_view);

        RenderTargets {
            width,
            height,
            hdr_view,
            terminator_view,
            gizmo_view,
            hdr_msaa_view,
            terminator_msaa_view,
            gizmo_msaa_view,
            depth_view,
            resolve_tex,
            post_bg,
            ref_tex_generation: self.ref_tex_generation,
        }
    }

    fn create_post_bind_group(
        &self,
        hdr_view: &TextureView,
        terminator_view: &TextureView,
        gizmo_view: &TextureView,
    ) -> BindGroup {
        let ref_view = self.ref_photo_view.as_ref().unwrap_or(&self.dummy_ref_view);
        self.device.create_bind_group(&BindGroupDescriptor {
            label: Some("post-bg"),
            layout: &self.post_bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: self.post_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(hdr_view),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureView(terminator_view),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::Sampler(&self.linear_sampler),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: BindingResource::TextureView(gizmo_view),
                },
                BindGroupEntry {
                    binding: 5,
                    resource: BindingResource::TextureView(ref_view),
                },
            ],
        })
    }

    fn ensure_targets_in_slot(
        &mut self,
        use_snapshot_targets: bool,
        width: u32,
        height: u32,
        need_resolve_tex: bool,
    ) -> bool {
        let existing_matches = {
            let slot = if use_snapshot_targets {
                &self.snapshot_targets
            } else {
                &self.targets
            };
            slot.as_ref()
                .is_some_and(|t| t.width == width && t.height == height)
        };
        if existing_matches {
            let needs_bg_refresh = {
                let slot = if use_snapshot_targets {
                    &self.snapshot_targets
                } else {
                    &self.targets
                };
                slot.as_ref()
                    .is_some_and(|t| t.ref_tex_generation != self.ref_tex_generation)
            };
            if needs_bg_refresh {
                let ref_view = self.ref_photo_view.as_ref().unwrap_or(&self.dummy_ref_view);
                let ref_gen = self.ref_tex_generation;
                let slot = if use_snapshot_targets {
                    &mut self.snapshot_targets
                } else {
                    &mut self.targets
                };
                if let Some(t) = slot.as_mut() {
                    t.post_bg = self.device.create_bind_group(&BindGroupDescriptor {
                        label: Some("post-bg"),
                        layout: &self.post_bgl,
                        entries: &[
                            BindGroupEntry {
                                binding: 0,
                                resource: self.post_buf.as_entire_binding(),
                            },
                            BindGroupEntry {
                                binding: 1,
                                resource: BindingResource::TextureView(&t.hdr_view),
                            },
                            BindGroupEntry {
                                binding: 2,
                                resource: BindingResource::TextureView(&t.terminator_view),
                            },
                            BindGroupEntry {
                                binding: 3,
                                resource: BindingResource::Sampler(&self.linear_sampler),
                            },
                            BindGroupEntry {
                                binding: 4,
                                resource: BindingResource::TextureView(&t.gizmo_view),
                            },
                            BindGroupEntry {
                                binding: 5,
                                resource: BindingResource::TextureView(ref_view),
                            },
                        ],
                    });
                    t.ref_tex_generation = ref_gen;
                }
            }
            if need_resolve_tex {
                let slot = if use_snapshot_targets {
                    &mut self.snapshot_targets
                } else {
                    &mut self.targets
                };
                if let Some(t) = slot.as_mut() {
                    if t.resolve_tex.is_none() {
                        let tex = self.device.create_texture(&TextureDescriptor {
                            label: Some("resolve-rgba8"),
                            size: Extent3d {
                                width,
                                height,
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: TextureDimension::D2,
                            format: self.resolve_format,
                            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
                            view_formats: &[],
                            texture_binding_view_dimension: None,
                        });
                        let view = tex.create_view(&TextureViewDescriptor::default());
                        t.resolve_tex = Some((tex, view));
                    }
                }
            }
            return false;
        }
        let built = self.build_render_targets(width, height, need_resolve_tex);
        if use_snapshot_targets {
            self.snapshot_targets = Some(built);
        } else {
            self.targets = Some(built);
            self.last_forward_key = None;
        }
        true
    }

    /// Renders Stages 1–3 directly into a swapchain/surface `TextureView` (used by WASM WebGPU and Android JNI).
    #[allow(clippy::too_many_arguments)]
    pub fn render_to_view(
        &mut self,
        state: &HeliodonState,
        skin_override: Option<&SkinningUniforms>,
        target_view: &TextureView,
        width: u32,
        height: u32,
        dpr: f32,
        output_needs_srgb_encode: bool,
    ) -> Result<(), RenderError> {
        self.render_full_to_view(
            state,
            skin_override,
            None,
            target_view,
            width,
            height,
            dpr,
            output_needs_srgb_encode,
        )
    }

    /// Renders Stages 1–3 plus optional Diegetic 3D Light Gizmo passes directly into a swapchain `TextureView`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_full_to_view(
        &mut self,
        state: &HeliodonState,
        skin_override: Option<&SkinningUniforms>,
        gizmos: Option<(&GizmoUniforms, &GizmoUniforms)>,
        target_view: &TextureView,
        width: u32,
        height: u32,
        dpr: f32,
        output_needs_srgb_encode: bool,
    ) -> Result<(), RenderError> {
        let encoder = self.encode_3stage_into_view(
            state,
            skin_override,
            gizmos,
            Some(target_view),
            false,
            width,
            height,
            dpr,
            false,
            output_needs_srgb_encode,
        )?;
        self.queue.submit(Some(encoder.finish()));
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn encode_3stage_into_view(
        &mut self,
        state: &HeliodonState,
        skin_override: Option<&SkinningUniforms>,
        gizmos: Option<(&GizmoUniforms, &GizmoUniforms)>,
        external_resolve_view: Option<&TextureView>,
        use_snapshot_targets: bool,
        width: u32,
        height: u32,
        dpr: f32,
        transparent_bg: bool,
        output_needs_srgb_encode: bool,
    ) -> Result<CommandEncoder, RenderError> {
        let max_dim = self.device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width > max_dim || height > max_dim {
            return Err(RenderError::InvalidDimensions);
        }

        let resolved_slots = state.resolved_scene_slots();
        for (i, slot) in resolved_slots.iter().enumerate() {
            if !slot.enabled || slot.asset_id.is_empty() {
                continue;
            }
            let current_id = self.slot_meshes[i].as_ref().map(|m| m.asset_id.as_str());
            if current_id != Some(slot.asset_id.as_str()) {
                if let Some(m) = generate_procedural(&slot.asset_id) {
                    self.set_slot_mesh(i, &m)?;
                }
            }
        }

        let blocker_key = if state.lighting.shadow_blocker.enabled {
            let b = &state.lighting.shadow_blocker;
            let key = (
                (b.azimuth_deg * 10.0).round() as i32,
                (b.elevation_deg * 10.0).round() as i32,
                (b.size * 100.0).round() as i32,
            );
            if self.blocker_key != Some(key) || self.blocker_mesh.is_none() {
                let cpu_blocker = generate_shadow_blocker(b.azimuth_deg, b.elevation_deg, b.size);
                let v_bytes = bytemuck::cast_slice(&cpu_blocker.vertices);
                let i_bytes = bytemuck::cast_slice(&cpu_blocker.indices);
                let reused = if let Some(ref existing) = self.blocker_mesh {
                    if existing.vertex_count == cpu_blocker.vertices.len()
                        && existing.index_count == cpu_blocker.indices.len() as u32
                    {
                        self.queue.write_buffer(&existing.vertex_buf, 0, v_bytes);
                        self.queue.write_buffer(&existing.index_buf, 0, i_bytes);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !reused {
                    self.blocker_mesh = Some(Self::upload_mesh(&self.device, &self.queue, &cpu_blocker)?);
                }
                self.blocker_key = Some(key);
            }
            Some(key)
        } else {
            self.blocker_key
        };

        let targets_recreated = self.ensure_targets_in_slot(
            use_snapshot_targets,
            width,
            height,
            external_resolve_view.is_none(),
        );

        let allow_overlays = !transparent_bg && !use_snapshot_targets;
        let effective_ref_mode = if allow_overlays {
            state.reference.view_mode
        } else {
            RefViewMode::Off
        };
        let vp_3d = viewport_3d_rect(width, height, effective_ref_mode, state.reference.split_pos);
        let actual_split_pos = if effective_ref_mode == RefViewMode::Diptych {
            (vp_3d.x as f32 / width as f32).clamp(0.20, 0.80)
        } else {
            state.reference.split_pos.clamp(0.20, 0.80)
        };

        let slot_worlds = self.resolve_slot_world_matrices(state);
        let slot_worlds_bits: [[u32; 16]; MAX_SCENE_SLOTS] = std::array::from_fn(|i| {
            slot_worlds[i]
                .unwrap_or(Mat4::IDENTITY)
                .to_cols_array()
                .map(|v| v.to_bits())
        });

        let active_slot_idx = (state.active_slot as usize).min(MAX_SCENE_SLOTS - 1);
        let guides_wanted = allow_overlays
            && (state.guides.loomis_guides_enabled
                || state.guides.perspective_grid_mode != PerspectiveGridMode::Off
                || state.transform_mode != TransformToolMode::None);
        if guides_wanted {
            let g_key = GuideCacheKey {
                asset_id: state.asset.asset_id.clone(),
                active_slot: state.active_slot,
                slot_worlds_bits,
                transform_mode: state.transform_mode.to_u32(),
                active_transform_axis: self.active_transform_axis,
                turntable_bits: [
                    state.asset.turntable_deg.yaw.to_bits(),
                    state.asset.turntable_deg.pitch.to_bits(),
                    state.asset.turntable_deg.roll.to_bits(),
                ],
                loomis_enabled: state.guides.loomis_guides_enabled,
                loomis_offset_y_bits: state.guides.loomis_offset_y.to_bits(),
                loomis_scale_bits: state.guides.loomis_scale.to_bits(),
                grid_mode: state.guides.perspective_grid_mode.gpu_code(),
                grid_opacity_bits: state.guides.grid_opacity.to_bits(),
                cam_bits: [
                    state.camera.yaw_deg.to_bits(),
                    state.camera.pitch_deg.to_bits(),
                    state.camera.distance.to_bits(),
                    state.camera.target[0].to_bits(),
                    state.camera.target[1].to_bits(),
                    state.camera.target[2].to_bits(),
                    state.camera.focal_length_mm,
                ],
                cam_ortho: matches!(state.camera.projection, ProjectionMode::Ortho),
            };
            if self.last_guide_key.as_ref() != Some(&g_key) {
                let verts = build_guide_vertices_with_slots(
                    state,
                    &slot_worlds,
                    self.active_transform_axis,
                );
                self.guide_vbuf_count = verts.len() as u32;
                if !verts.is_empty() {
                    let g_bytes = bytemuck::cast_slice(&verts);
                    let reuse = self
                        .guide_vbuf
                        .as_ref()
                        .is_some_and(|(_, cap)| *cap >= g_bytes.len());
                    if reuse {
                        if let Some((ref buf, _)) = self.guide_vbuf {
                            self.queue.write_buffer(buf, 0, g_bytes);
                        }
                    } else {
                        let buf = self.device.create_buffer(&BufferDescriptor {
                            label: Some("guide-ribbon-vbuf"),
                            size: g_bytes.len() as u64,
                            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                            mapped_at_creation: false,
                        });
                        self.queue.write_buffer(&buf, 0, g_bytes);
                        self.guide_vbuf = Some((buf, g_bytes.len()));
                    }
                }
                self.last_guide_key = Some(g_key);
            }
        } else {
            self.guide_vbuf_count = 0;
            self.last_guide_key = None;
        }
        let draw_guides = allow_overlays && self.guide_vbuf_count > 0;

        let legacy_single = state.scene_slots.is_empty();
        let enabled_count = resolved_slots
            .iter()
            .enumerate()
            .filter(|(i, s)| s.enabled && self.slot_meshes[*i].is_some())
            .count();
        let multi_or_xform = allow_overlays
            && (enabled_count > 1 || state.transform_mode != TransformToolMode::None);

        let mut slot_enabled_mask = 0_u8;
        let mut slot_mirror = [false; MAX_SCENE_SLOTS];
        let mut slot_xform_bytes = [[0_u8; 144]; MAX_SCENE_SLOTS];
        let mut slot_xform_hashes = [0_u64; MAX_SCENE_SLOTS];
        let mut slot_skin_hashes = [0_u64; MAX_SCENE_SLOTS];
        let mut scene_bounds: Option<(Vec3, f32)> = None;

        for (i, slot) in resolved_slots.iter().enumerate() {
            if !slot.enabled || self.slot_meshes[i].is_none() {
                continue;
            }
            slot_enabled_mask |= 1_u8 << i;

            let world = slot_worlds[i].unwrap_or(Mat4::IDENTITY);
            let center = world.w_axis.truncate();
            let sx = world.x_axis.truncate().length();
            let sy = world.y_axis.truncate().length();
            let sz = world.z_axis.truncate().length();
            let radius = sx.max(sy).max(sz).max(0.05) * 0.50;
            scene_bounds = Some(merge_bounding_spheres(scene_bounds, center, radius));

            let skin_u = if let Some(ref rig) = self.slot_hand_rigs[i] {
                if legacy_single && i == 0 {
                    skin_override.copied().unwrap_or_else(|| {
                        evaluate_hand_rig(rig, &state.asset.hand_pose, &state.asset.turntable_deg)
                            .skinning
                    })
                } else {
                    evaluate_hand_rig(rig, &state.asset.hand_pose, &TurntableDeg::default())
                        .skinning
                }
            } else if i == 0 {
                if let Some(ov) = skin_override {
                    *ov
                } else if legacy_single {
                    StateController::build_skinning_uniforms_from(state)
                } else {
                    SkinningUniforms::default()
                }
            } else {
                SkinningUniforms::default()
            };

            let is_mirrored_hand = (skin_u.skin_meta[2] & SKIN_FLAG_MIRROR_X) != 0;
            slot_mirror[i] = is_mirrored_hand;

            let model_mat = if legacy_single && i == 0 {
                Mat4::IDENTITY
            } else {
                world
            };
            let mut flags = 0_u32;
            if self.slot_hand_rigs[i].is_some() || (i == 0 && skin_override.is_some()) {
                flags |= SLOT_FLAG_SKINNED;
            }
            if is_mirrored_hand {
                flags |= SLOT_FLAG_MIRROR_X;
            }
            if multi_or_xform && i == active_slot_idx {
                flags |= SLOT_FLAG_SELECTED;
            }
            if multi_or_xform {
                flags |= SLOT_FLAG_MULTI_ACTIVE;
            }

            let xform_u = SlotTransformUniforms {
                model_matrix: model_mat.to_cols_array_2d(),
                normal_matrix: mat4_normal_matrix(model_mat),
                slot_flags: [flags, i as u32, 0, 0],
            };
            let x_bytes: [u8; 144] = bytes_of(&xform_u)
                .try_into()
                .expect("SlotTransformUniforms 144B");
            let s_bytes: [u8; 2064] = bytes_of(&skin_u)
                .try_into()
                .expect("SkinningUniforms 2064B");

            slot_xform_bytes[i] = x_bytes;
            slot_xform_hashes[i] = fnv1a_64(&x_bytes);
            slot_skin_hashes[i] = fnv1a_64(&s_bytes);

            if self.last_slot_xform[i].as_ref() != Some(&x_bytes) {
                self.queue.write_buffer(&self.slot_xform_bufs[i], 0, &x_bytes);
                self.last_slot_xform[i] = Some(x_bytes);
            }
            if self.last_slot_skinning[i] != Some(skin_u) {
                self.queue.write_buffer(&self.slot_skinning_bufs[i], 0, &s_bytes);
                self.last_slot_skinning[i] = Some(skin_u);
            }
        }

        let cam_u = StateController::build_camera_uniforms_from(state, vp_3d.w, vp_3d.h, dpr);
        let rig_u =
            StateController::build_light_rig_uniforms_with_bounds(state, &self.tier, scene_bounds);
        let mat_u = StateController::build_material_uniforms_from(state);
        let draw_gizmos = gizmos.is_some_and(|(front, _)| front.gizmo_meta[0] > 0);
        let has_ref_tex = self.ref_photo_view.is_some();
        let ref_aspect = self
            .ref_photo_dims
            .map(|(rw, rh)| rw as f32 / rh.max(1) as f32)
            .unwrap_or(1.0);
        let mut post_u = StateController::build_post_process_uniforms_with_ref(
            state,
            width,
            height,
            transparent_bg,
            output_needs_srgb_encode,
            has_ref_tex,
            ref_aspect,
            effective_ref_mode,
            actual_split_pos,
        );
        if draw_gizmos || draw_guides {
            post_u.modes_packed[2] |= POST_OVERLAY_GIZMOS_ACTIVE;
        }

        let cam_bytes: [u8; 256] = bytes_of(&cam_u).try_into().expect("CameraUniforms 256B");
        let rig_bytes: [u8; 528] = bytes_of(&rig_u).try_into().expect("LightRigUniforms 528B");
        let mat_bytes: [u8; 96] = bytes_of(&mat_u).try_into().expect("MaterialUniforms 96B");
        let post_bytes: [u8; 128] = bytes_of(&post_u).try_into().expect("PostProcessUniforms 128B");

        if self.last_cam_u.as_ref() != Some(&cam_bytes) {
            self.queue.write_buffer(&self.camera_buf, 0, &cam_bytes);
            self.last_cam_u = Some(cam_bytes);
        }
        if self.last_rig_u.as_ref() != Some(&rig_bytes) {
            self.queue.write_buffer(&self.light_rig_buf, 0, &rig_bytes);
            self.last_rig_u = Some(rig_bytes);
        }
        if self.last_mat_u.as_ref() != Some(&mat_bytes) {
            self.queue.write_buffer(&self.material_buf, 0, &mat_bytes);
            self.last_mat_u = Some(mat_bytes);
        }
        if self.last_post_u.as_ref() != Some(&post_bytes) {
            self.queue.write_buffer(&self.post_buf, 0, &post_bytes);
            self.last_post_u = Some(post_bytes);
        }

        if let Some((front_u, back_u)) = gizmos {
            if draw_gizmos {
                self.queue.write_buffer(&self.gizmo_front_buf, 0, bytes_of(front_u));
                self.queue.write_buffer(&self.gizmo_back_buf, 0, bytes_of(back_u));
            }
        }

        let lighting_bg_key = self.resolve_lighting_keys(state);

        let key_casts_shadow = state.lighting.lights.first().is_some_and(|l| {
            l.enabled
                && !l.muted
                && l.casts_shadow
                && (rig_u.rig_counts[1] >= 4 || rig_u.rig_counts[1] == 0)
        });
        let shadow_key = ShadowPassKey {
            slot_generations: self.slot_generations,
            slot_enabled_mask,
            slot_xform_hashes,
            slot_skin_hashes,
            ground_plane_enabled: state.asset.ground_plane_enabled,
            key_casts_shadow,
            key_light_view_proj: bytes_of(&rig_u.key_light_view_proj)
                .try_into()
                .expect("mat4 64B"),
            blocker_enabled: state.lighting.shadow_blocker.enabled,
            blocker_key,
            shadow_map_size: self.tier.shadow_map_size,
        };
        let need_shadow_pass = key_casts_shadow && self.last_shadow_key.as_ref() != Some(&shadow_key);
        if need_shadow_pass {
            self.shadow_pass_version = self.shadow_pass_version.saturating_add(1);
            self.last_shadow_key = Some(shadow_key);
        } else if !key_casts_shadow {
            self.last_shadow_key = Some(shadow_key);
        }

        let hdri_source_key = (
            lighting_bg_key.use_custom_hdri,
            lighting_bg_key.hdri_idx,
            lighting_bg_key.custom_hdri_gen,
        );
        let gobo_tex_key = (
            lighting_bg_key.use_custom_gobo,
            lighting_bg_key.gobo_idx,
            lighting_bg_key.custom_gobo_gen,
        );
        let matcap_tex_key = (
            lighting_bg_key.use_custom_matcap,
            lighting_bg_key.matcap_idx,
            lighting_bg_key.custom_matcap_gen,
        );
        let forward_key = ForwardPassKey {
            slot_generations: self.slot_generations,
            slot_enabled_mask,
            slot_xform_bytes,
            slot_skin_hashes,
            ground_plane_enabled: state.asset.ground_plane_enabled,
            shadow_pass_version: self.shadow_pass_version,
            hdri_source_key,
            gobo_tex_key,
            matcap_tex_key,
            cam_bytes,
            rig_bytes,
            mat_bytes,
            width,
            height,
            vp_3d: (vp_3d.x, vp_3d.y, vp_3d.w, vp_3d.h),
            msaa_samples: self.msaa_samples,
        };
        let need_forward_pass = if use_snapshot_targets {
            true
        } else {
            let skip = !targets_recreated && self.last_forward_key.as_deref() == Some(&forward_key);
            if !skip {
                self.last_forward_key = Some(Box::new(forward_key));
            }
            !skip
        };

        if need_forward_pass {
            let _ = self.ensure_lighting_bind_group(lighting_bg_key);
        }

        let targets = if use_snapshot_targets {
            self.snapshot_targets.as_ref().expect("snapshot_targets populated")
        } else {
            self.targets.as_ref().expect("targets populated")
        };
        let resolve_target = external_resolve_view.unwrap_or_else(|| {
            &targets
                .resolve_tex
                .as_ref()
                .expect("resolve_tex populated")
                .1
        });

        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor {
                label: Some("formcore-3stage-encoder"),
            });

        // Stage 1: Key Shadow Pass (skipped when shadow key unchanged or key light casts no shadow)
        if need_shadow_pass {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("stage1-shadow-pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.0),
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_pipeline);
            for i in 0..MAX_SCENE_SLOTS {
                if (slot_enabled_mask & (1_u8 << i)) == 0 {
                    continue;
                }
                if let Some(ref mb) = self.slot_meshes[i] {
                    pass.set_bind_group(0, &self.slot_scene_bgs[i], &[]);
                    pass.set_vertex_buffer(0, mb.vertex_buf.slice(..));
                    pass.set_index_buffer(mb.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..mb.index_count, 0, 0..1);
                }
            }

            if state.lighting.shadow_blocker.enabled {
                if let Some(ref blocker) = self.blocker_mesh {
                    pass.set_bind_group(0, &self.ground_scene_bg, &[]);
                    pass.set_vertex_buffer(0, blocker.vertex_buf.slice(..));
                    pass.set_index_buffer(blocker.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..blocker.index_count, 0, 0..1);
                }
            }
        }

        // Stage 2: Forward HDR + MRT Terminator Pass (skipped when only Post-Process or Gizmo fade changed)
        if need_forward_pass {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("stage2-forward-pbr-pass"),
                color_attachments: &[
                    Some(RenderPassColorAttachment {
                        view: targets.hdr_msaa_view.as_ref().unwrap_or(&targets.hdr_view),
                        depth_slice: None,
                        resolve_target: targets.hdr_msaa_view.as_ref().map(|_| &targets.hdr_view),
                        ops: Operations {
                            load: LoadOp::Clear(Color::TRANSPARENT),
                            store: if targets.hdr_msaa_view.is_some() {
                                StoreOp::Discard
                            } else {
                                StoreOp::Store
                            },
                        },
                    }),
                    Some(RenderPassColorAttachment {
                        view: targets
                            .terminator_msaa_view
                            .as_ref()
                            .unwrap_or(&targets.terminator_view),
                        depth_slice: None,
                        resolve_target: targets
                            .terminator_msaa_view
                            .as_ref()
                            .map(|_| &targets.terminator_view),
                        ops: Operations {
                            load: LoadOp::Clear(Color::TRANSPARENT),
                            store: if targets.terminator_msaa_view.is_some() {
                                StoreOp::Discard
                            } else {
                                StoreOp::Store
                            },
                        },
                    }),
                ],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &targets.depth_view,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.0),
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_viewport(
                vp_3d.x as f32,
                vp_3d.y as f32,
                vp_3d.w as f32,
                vp_3d.h as f32,
                0.0,
                1.0,
            );
            pass.set_scissor_rect(vp_3d.x, vp_3d.y, vp_3d.w, vp_3d.h);
            let lighting_bg = &self
                .active_lighting_bg
                .as_ref()
                .expect("lighting bind group populated")
                .1;
            for (i, &is_mirrored) in slot_mirror.iter().enumerate() {
                if (slot_enabled_mask & (1_u8 << i)) == 0 {
                    continue;
                }
                if let Some(ref mb) = self.slot_meshes[i] {
                    let subject_pipeline = if is_mirrored {
                        &self.forward_pipeline_cw
                    } else {
                        &self.forward_pipeline
                    };
                    pass.set_pipeline(subject_pipeline);
                    pass.set_bind_group(0, &self.slot_scene_bgs[i], &[]);
                    pass.set_bind_group(1, lighting_bg, &[]);
                    pass.set_vertex_buffer(0, mb.vertex_buf.slice(..));
                    pass.set_index_buffer(mb.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..mb.index_count, 0, 0..1);
                }
            }

            if state.asset.ground_plane_enabled {
                pass.set_pipeline(&self.forward_pipeline);
                pass.set_bind_group(0, &self.ground_scene_bg, &[]);
                pass.set_vertex_buffer(0, self.ground_mesh.vertex_buf.slice(..));
                pass.set_index_buffer(
                    self.ground_mesh.index_buf.slice(..),
                    wgpu::IndexFormat::Uint32,
                );
                pass.draw_indexed(0..self.ground_mesh.index_count, 0, 0..1);
            }
        }

        // Stage 2.5: 2-Pass 3D Loomis/Grid Guides & Diegetic 3D Light Gizmo Overlay Pass
        if draw_gizmos || draw_guides {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("stage2b-gizmo-overlay-pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: targets.gizmo_msaa_view.as_ref().unwrap_or(&targets.gizmo_view),
                    depth_slice: None,
                    resolve_target: targets.gizmo_msaa_view.as_ref().map(|_| &targets.gizmo_view),
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: if targets.gizmo_msaa_view.is_some() {
                            StoreOp::Discard
                        } else {
                            StoreOp::Store
                        },
                    },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &targets.depth_view,
                    depth_ops: Some(Operations {
                        load: LoadOp::Load,
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_viewport(
                vp_3d.x as f32,
                vp_3d.y as f32,
                vp_3d.w as f32,
                vp_3d.h as f32,
                0.0,
                1.0,
            );
            pass.set_scissor_rect(vp_3d.x, vp_3d.y, vp_3d.w, vp_3d.h);
            if draw_guides {
                if let Some((ref vbuf, _)) = self.guide_vbuf {
                    pass.set_vertex_buffer(0, vbuf.slice(..));
                    pass.set_pipeline(&self.guide_pipeline_back);
                    pass.set_bind_group(0, &self.guide_back_bg, &[]);
                    pass.draw(0..self.guide_vbuf_count, 0..1);

                    pass.set_pipeline(&self.guide_pipeline_front);
                    pass.set_bind_group(0, &self.guide_front_bg, &[]);
                    pass.draw(0..self.guide_vbuf_count, 0..1);
                }
            }
            if draw_gizmos {
                if let Some((front_u, _)) = gizmos {
                    let count = front_u.gizmo_meta[0].min(4);
                    pass.set_pipeline(&self.gizmo_pipeline_back);
                    pass.set_bind_group(0, &self.gizmo_back_bg, &[]);
                    pass.draw(0..6, 0..count);

                    pass.set_pipeline(&self.gizmo_pipeline_front);
                    pass.set_bind_group(0, &self.gizmo_front_bg, &[]);
                    pass.draw(0..6, 0..count);
                }
            }
        }

        // Stage 3: Resolve Post-Process Pass
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("stage3-resolve-post-pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: resolve_target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.resolve_pipeline);
            pass.set_bind_group(0, &targets.post_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        Ok(encoder)
    }

    /// Executes Stages 1–3 on the supplied `HeliodonState` and returns tightly packed RGBA8 pixels.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_to_rgba8(
        &mut self,
        state: &HeliodonState,
        width: u32,
        height: u32,
        transparent_bg: bool,
    ) -> Result<RenderedFrame, RenderError> {
        self.render_with_skinning_to_rgba8(state, None, width, height, transparent_bg)
    }

    /// Executes Stages 1–3 into dedicated snapshot targets so live viewport targets and caches stay intact.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_snapshot_to_rgba8(
        &mut self,
        state: &HeliodonState,
        skin_override: Option<&SkinningUniforms>,
        width: u32,
        height: u32,
        transparent_bg: bool,
    ) -> Result<RenderedFrame, RenderError> {
        let mut rgba8 = Vec::new();
        let (w, h, tier_level) = self.render_full_to_rgba8_into(
            state,
            skin_override,
            None,
            width,
            height,
            1.0,
            transparent_bg,
            true,
            0,
            &mut rgba8,
        )?;
        Ok(RenderedFrame {
            width: w,
            height: h,
            tier_level,
            rgba8,
        })
    }

    /// Executes Stages 1–3 with an optional 64-joint `SkinningUniforms` override.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_with_skinning_to_rgba8(
        &mut self,
        state: &HeliodonState,
        skin_override: Option<&SkinningUniforms>,
        width: u32,
        height: u32,
        transparent_bg: bool,
    ) -> Result<RenderedFrame, RenderError> {
        self.render_full_to_rgba8(
            state,
            skin_override,
            None,
            width,
            height,
            1.0,
            transparent_bg,
        )
    }

    /// Executes Stages 1–3 + optional Diegetic 3D Light Gizmos with explicit DPR and bounded GPU poll timeout.
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(clippy::too_many_arguments)]
    pub fn render_full_to_rgba8(
        &mut self,
        state: &HeliodonState,
        skin_override: Option<&SkinningUniforms>,
        gizmos: Option<(&GizmoUniforms, &GizmoUniforms)>,
        width: u32,
        height: u32,
        dpr: f32,
        transparent_bg: bool,
    ) -> Result<RenderedFrame, RenderError> {
        let mut rgba8 = Vec::new();
        let (w, h, tier_level) = self.render_full_to_rgba8_into(
            state,
            skin_override,
            gizmos,
            width,
            height,
            dpr,
            transparent_bg,
            false,
            0,
            &mut rgba8,
        )?;
        Ok(RenderedFrame {
            width: w,
            height: h,
            tier_level,
            rgba8,
        })
    }

    /// Executes Stages 1–3 into a caller-owned buffer (with optional `prefix_bytes` header reservation).
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(clippy::too_many_arguments)]
    pub fn render_full_to_rgba8_into(
        &mut self,
        state: &HeliodonState,
        skin_override: Option<&SkinningUniforms>,
        gizmos: Option<(&GizmoUniforms, &GizmoUniforms)>,
        width: u32,
        height: u32,
        dpr: f32,
        transparent_bg: bool,
        use_snapshot_targets: bool,
        prefix_bytes: usize,
        out: &mut Vec<u8>,
    ) -> Result<(u32, u32, u32), RenderError> {
        let mut encoder = self.encode_3stage_into_view(
            state,
            skin_override,
            gizmos,
            None,
            use_snapshot_targets,
            width,
            height,
            dpr,
            transparent_bg,
            true,
        )?;
        let padded_row =
            try_aligned_rgba8_bytes_per_row(width).ok_or(RenderError::InvalidDimensions)?;
        let buf_size = (padded_row as u64) * (height as u64);
        let needs_alloc = match self.staging_buf {
            Some((_, cap)) => cap < buf_size,
            None => true,
        };
        if needs_alloc {
            let staging = self.device.create_buffer(&BufferDescriptor {
                label: Some("rgba8-readback-staging"),
                size: buf_size,
                usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.staging_buf = Some((staging, buf_size));
        }

        {
            let targets = if use_snapshot_targets {
                self.snapshot_targets
                    .as_ref()
                    .expect("snapshot_targets populated")
            } else {
                self.targets.as_ref().expect("targets populated")
            };
            let resolve_tex = &targets
                .resolve_tex
                .as_ref()
                .expect("resolve_tex populated")
                .0;
            let staging = &self
                .staging_buf
                .as_ref()
                .expect("staging_buf populated")
                .0;
            encoder.copy_texture_to_buffer(
                TexelCopyTextureInfo {
                    texture: resolve_tex,
                    mip_level: 0,
                    origin: Origin3d::ZERO,
                    aspect: TextureAspect::All,
                },
                TexelCopyBufferInfo {
                    buffer: staging,
                    layout: TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(padded_row),
                        rows_per_image: Some(height),
                    },
                },
                Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }

        self.queue.submit(Some(encoder.finish()));

        let readback_res = {
            let staging = &self
                .staging_buf
                .as_ref()
                .expect("staging_buf populated")
                .0;
            let slice = staging.slice(..buf_size);
            let (tx, rx) = mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |res| {
                let _ = tx.send(res);
            });
            if let Err(e) = self.device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(5)),
            }) {
                Err(RenderError::GpuPoll(format!("{e:?}")))
            } else {
                match rx.recv() {
                    Ok(Ok(())) => match slice.get_mapped_range() {
                        Ok(mapped) => {
                            let ok = unpack_padded_rgba8_into(
                                &mapped,
                                width,
                                height,
                                padded_row,
                                prefix_bytes,
                                out,
                            );
                            drop(mapped);
                            staging.unmap();
                            if ok {
                                Ok(())
                            } else {
                                Err(RenderError::InvalidDimensions)
                            }
                        }
                        Err(e) => {
                            staging.unmap();
                            Err(RenderError::BufferMap(format!("{e:?}")))
                        }
                    },
                    Ok(Err(e)) => Err(RenderError::BufferMap(format!("{e:?}"))),
                    Err(e) => Err(RenderError::BufferMap(e.to_string())),
                }
            }
        };
        if let Err(err) = readback_res {
            self.staging_buf = None;
            return Err(err);
        }

        Ok((width, height, self.tier.tier as u32))
    }

    /// Renders a 3-Slot horizontal Contact Sheet (`3 * tile_width` x `tile_height`, transparent-capable)
    /// using `camera.slots[0..3]` and falling back to canonical `Front / 3/4 / Side` angles for empty slots.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_contact_sheet_3slot_rgba8(
        &mut self,
        state: &HeliodonState,
        skin_override: Option<&SkinningUniforms>,
        tile_width: u32,
        tile_height: u32,
        transparent_bg: bool,
    ) -> Result<RenderedFrame, RenderError> {
        let max_dim = self.device.limits().max_texture_dimension_2d;
        if tile_width == 0 || tile_height == 0 || tile_width > max_dim || tile_height > max_dim {
            return Err(RenderError::InvalidDimensions);
        }
        let total_w = tile_width
            .checked_mul(3)
            .ok_or(RenderError::InvalidDimensions)?;
        let total_bytes = (total_w as usize)
            .checked_mul(tile_height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or(RenderError::InvalidDimensions)?;
        let mut sheet_rgba = vec![0_u8; total_bytes];
        let slots = resolve_contact_sheet_cameras(state);
        let tile_row_bytes = (tile_width as usize) * 4;
        let sheet_row_bytes = (total_w as usize) * 4;

        for (slot_idx, slot) in slots.iter().enumerate() {
            let mut tile_state = state.clone();
            tile_state.camera.yaw_deg = slot.yaw_deg;
            tile_state.camera.pitch_deg = slot.pitch_deg;
            tile_state.camera.distance = slot.distance;
            tile_state.camera.target = slot.target;
            tile_state.camera.projection = slot.projection;
            tile_state.camera.focal_length_mm = slot.focal_length_mm;

            let frame = self.render_snapshot_to_rgba8(
                &tile_state,
                skin_override,
                tile_width,
                tile_height,
                transparent_bg,
            )?;
            let x_off = slot_idx * tile_row_bytes;
            for y in 0..(tile_height as usize) {
                let src_start = y * tile_row_bytes;
                let dst_start = y * sheet_row_bytes + x_off;
                sheet_rgba[dst_start..dst_start + tile_row_bytes]
                    .copy_from_slice(&frame.rgba8[src_start..src_start + tile_row_bytes]);
            }
        }

        Ok(RenderedFrame {
            width: total_w,
            height: tile_height,
            tier_level: self.tier.tier as u32,
            rgba8: sheet_rgba,
        })
    }

    /// Renders a 3-Slot Contact Sheet and encodes it as a PNG with embedded `heliodon_state_v2` `iTXt`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_contact_sheet_3slot_png(
        &mut self,
        state: &HeliodonState,
        skin_override: Option<&SkinningUniforms>,
        tile_width: u32,
        tile_height: u32,
        transparent_bg: bool,
    ) -> Result<Vec<u8>, RenderError> {
        let frame = self.render_contact_sheet_3slot_rgba8(
            state,
            skin_override,
            tile_width,
            tile_height,
            transparent_bg,
        )?;
        encode_rgba8_png_with_state(frame.width, frame.height, &frame.rgba8, state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padded_stride_unpacker_handles_unaligned_347x513() {
        let w = 347_u32;
        let h = 513_u32;
        let stride = aligned_rgba8_bytes_per_row(w);
        assert_eq!(stride % 256, 0);
        assert!(stride > w * 4);

        let mut padded = vec![0xAA_u8; (stride * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let off = (y * stride + x * 4) as usize;
                padded[off] = (x & 0xff) as u8;
                padded[off + 1] = (y & 0xff) as u8;
                padded[off + 2] = 0x55;
                padded[off + 3] = 0xff;
            }
        }
        let tight = unpack_padded_rgba8(&padded, w, h, stride);
        assert_eq!(tight.len(), (w * h * 4) as usize);
        let check_off = ((512 * w + 346) * 4) as usize;
        assert_eq!(&tight[check_off..check_off + 4], &[(346 & 0xff) as u8, (512 & 0xff) as u8, 0x55, 0xff]);
    }

    #[test]
    fn custom_hdri_validates_dimensions_and_binds_cleanly() {
        let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default())
            .expect("headless GPU engine");
        assert!(engine.set_custom_hdri(0, 4, &[]).is_err());
        assert!(engine.set_custom_hdri(4, 2, &[[1.0; 4]; 3]).is_err());
        let pixels = vec![[0.8, 0.7, 0.6, 1.0]; 8];
        engine
            .set_custom_hdri(4, 2, &pixels)
            .expect("4x2 custom HDRI uploads");
    }

    #[test]
    fn quality_overrides_staging_reuse_and_idle_trim_work() {
        let mut engine = FormCoreEngine::new_headless(HeadlessConfig {
            msaa_enabled: Some(false),
            shadow_map_size_override: Some(1024),
            ..Default::default()
        })
        .expect("headless low-memory GPU engine");
        assert_eq!(engine.msaa_samples, 1);
        assert_eq!(engine.tier().shadow_map_size, 1024);

        let state = HeliodonState::default();
        let f1 = engine.render_to_rgba8(&state, 160, 120, false).expect("first frame");
        assert_eq!(f1.rgba8.len(), 160 * 120 * 4);
        let f2 = engine.render_to_rgba8(&state, 128, 96, false).expect("smaller reused staging frame");
        assert_eq!(f2.rgba8.len(), 128 * 96 * 4);

        engine.release_transient_gpu_memory();
        assert!(engine.targets.is_none());
        assert!(engine.staging_buf.is_none());

        let f3 = engine.render_to_rgba8(&state, 192, 144, false).expect("post-trim re-render");
        assert_eq!(f3.rgba8.len(), 192 * 144 * 4);
    }
}
