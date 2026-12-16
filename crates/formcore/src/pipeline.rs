//! 3-stage headless & surface `wgpu 31` rendering pipeline for Heliodon.

use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

use bytemuck::bytes_of;
use wgpu::{
    Adapter, AddressMode, BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout,
    BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingResource, BindingType, BlendState,
    Buffer, BufferBindingType, BufferDescriptor, BufferUsages, Color, ColorTargetState,
    ColorWrites, CommandEncoder, CommandEncoderDescriptor, CompareFunction, DepthBiasState,
    DepthStencilState, Device, DeviceDescriptor, Extent3d, Face, FilterMode, FragmentState,
    FrontFace, Instance, InstanceDescriptor, Limits, LoadOp, MipmapFilterMode, MultisampleState,
    Operations, Origin3d, PipelineCompilationOptions, PipelineLayoutDescriptor, PolygonMode,
    PowerPreference, PrimitiveState, PrimitiveTopology, Queue, RenderPassColorAttachment,
    RenderPassDepthStencilAttachment, RenderPassDescriptor, RenderPipeline,
    RenderPipelineDescriptor, RequestAdapterOptions, Sampler, SamplerBindingType, SamplerDescriptor,
    ShaderModuleDescriptor, ShaderSource, ShaderStages, StencilState, StoreOp,
    TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect, TextureDescriptor,
    TextureDimension, TextureFormat, TextureFormatFeatureFlags, TextureSampleType,
    TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension, VertexState,
};
#[cfg(not(target_arch = "wasm32"))]
use wgpu::TexelCopyBufferInfo;

use crate::capability::{probe_adapter_tier, SurfaceTargetProfile, TierConfig};
use crate::color::{linear_srgb_to_oklab_l, srgb_to_linear};
use crate::hdri::{
    build_prefiltered_ibl, generate_procedural_hdri, pack_hdr_rgba16f, pack_hdr_rgba8_tier2,
    PrefilteredIbl,
};
use crate::mesh::{FormMesh, FormVertex};
use crate::procedural::{generate_ground_plane, generate_procedural, generate_shadow_blocker};
use crate::sss_lut::{generate_penner_sss_lut, SSS_LUT_HEIGHT, SSS_LUT_WIDTH};
use crate::state::{HdriSource, HeliodonState, StateController};
use crate::uniforms::{
    CameraUniforms, GizmoUniforms, LightRigUniforms, MaterialUniforms, PostProcessUniforms,
    SkinningUniforms, MATERIAL_FLAG_GROUND_PLANE, MATERIAL_PRESET_MATTE_CLAY,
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
/// tightly packed `width * height * 4` RGBA8 bytes.
pub fn unpack_padded_rgba8(
    padded: &[u8],
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
) -> Vec<u8> {
    let Some(row_bytes) = (width as usize).checked_mul(4) else {
        return Vec::new();
    };
    let stride = padded_bytes_per_row as usize;
    if row_bytes == 0 || height == 0 || stride < row_bytes {
        return Vec::new();
    }
    let Some(last_row_off) = (height as usize - 1).checked_mul(stride) else {
        return Vec::new();
    };
    let Some(min_padded_len) = last_row_off.checked_add(row_bytes) else {
        return Vec::new();
    };
    if padded.len() < min_padded_len {
        return Vec::new();
    }
    let Some(total_tight) = row_bytes.checked_mul(height as usize) else {
        return Vec::new();
    };
    let mut tight = Vec::with_capacity(total_tight);
    for y in 0..(height as usize) {
        let start = y * stride;
        let end = start + row_bytes;
        tight.extend_from_slice(&padded[start..end]);
    }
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
    resolve_tex: Texture,
    resolve_view: TextureView,
    post_bg: BindGroup,
}

struct MeshBuffers {
    asset_id: String,
    vertex_buf: Buffer,
    index_buf: Buffer,
    index_count: u32,
}

pub struct FormCoreEngine {
    device: Device,
    queue: Queue,
    tier: TierConfig,
    msaa_samples: u32,
    resolve_format: TextureFormat,

    camera_buf: Buffer,
    light_rig_buf: Buffer,
    material_buf: Buffer,
    skinning_buf: Buffer,
    post_buf: Buffer,

    #[allow(dead_code)]
    ground_material_buf: Buffer,
    #[allow(dead_code)]
    identity_skin_buf: Buffer,
    gizmo_front_buf: Buffer,
    gizmo_back_buf: Buffer,

    scene_bg: BindGroup,
    ground_scene_bg: BindGroup,
    lighting_tex_bgl: BindGroupLayout,
    lighting_bgls: [Option<BindGroup>; 4],
    custom_hdri_bg: Option<BindGroup>,

    gizmo_front_bg: BindGroup,
    gizmo_back_bg: BindGroup,

    shadow_view: TextureView,
    shadow_sampler: Sampler,
    sss_lut_view: TextureView,
    post_bgl: BindGroupLayout,
    linear_sampler: Sampler,
    hdri_sampler: Sampler,

    shadow_pipeline: RenderPipeline,
    forward_pipeline: RenderPipeline,
    gizmo_pipeline_front: RenderPipeline,
    gizmo_pipeline_back: RenderPipeline,
    resolve_pipeline: RenderPipeline,

    cpu_mesh: Arc<FormMesh>,
    mesh: MeshBuffers,
    ground_mesh: MeshBuffers,
    blocker_mesh: Option<MeshBuffers>,
    blocker_key: Option<(i32, i32, i32)>,
    targets: Option<RenderTargets>,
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

        let msaa_samples = if config.msaa_enabled == Some(false) {
            1
        } else {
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
            if depth_4x
                && supports_4x_color(tier.hdr_format)
                && supports_4x_color(TextureFormat::R8Unorm)
                && supports_4x_color(TextureFormat::Rgba8Unorm)
            {
                4
            } else {
                1
            }
        };

        Self::from_device_with_msaa(
            device,
            queue,
            tier,
            TextureFormat::Rgba8Unorm,
            msaa_samples,
        )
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
        let skinning_buf =
            create_uniform_buf("skinning-uniforms", std::mem::size_of::<SkinningUniforms>());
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
        let gizmo_front_buf = create_uniform_buf(
            "gizmo-front-uniforms",
            std::mem::size_of::<GizmoUniforms>(),
        );
        let gizmo_back_buf = create_uniform_buf(
            "gizmo-back-uniforms",
            std::mem::size_of::<GizmoUniforms>(),
        );

        let ground_mat = MaterialUniforms {
            base_color_roughness: [0.09, 0.095, 0.105, 0.92],
            surface_params: [0.0, 0.0, 1.0, 0.0],
            sss_scatter_color: [0.0, 0.0, 0.0, 2.0],
            material_flags: [MATERIAL_PRESET_MATTE_CLAY, 0, 0, MATERIAL_FLAG_GROUND_PLANE],
        };
        queue.write_buffer(&ground_material_buf, 0, bytes_of(&ground_mat));
        let identity_skin = SkinningUniforms::default();
        queue.write_buffer(&identity_skin_buf, 0, bytes_of(&identity_skin));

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
            ],
        });

        let scene_bg = device.create_bind_group(&BindGroupDescriptor {
            label: Some("scene-bg"),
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
                    resource: skinning_buf.as_entire_binding(),
                },
            ],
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
        let sss_lut_bytes = generate_penner_sss_lut();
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
            &sss_lut_bytes,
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

        // Built-in studio HDRIs are generated & uploaded lazily on first use.
        let lighting_bgls: [Option<BindGroup>; 4] = [None, None, None, None];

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
        let forward_pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("forward-pbr-pipeline"),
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
                front_face: FrontFace::Ccw,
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
                        format: TextureFormat::R8Unorm,
                        blend: None,
                        write_mask: ColorWrites::RED,
                    }),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });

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
            resolve_format,
            camera_buf,
            light_rig_buf,
            material_buf,
            skinning_buf,
            post_buf,
            ground_material_buf,
            identity_skin_buf,
            gizmo_front_buf,
            gizmo_back_buf,
            scene_bg,
            ground_scene_bg,
            lighting_tex_bgl,
            lighting_bgls,
            custom_hdri_bg: None,
            gizmo_front_bg,
            gizmo_back_bg,
            shadow_view,
            shadow_sampler,
            sss_lut_view,
            post_bgl,
            linear_sampler,
            hdri_sampler,
            shadow_pipeline,
            forward_pipeline,
            gizmo_pipeline_front,
            gizmo_pipeline_back,
            resolve_pipeline,
            cpu_mesh: Arc::new(default_mesh),
            mesh,
            ground_mesh,
            blocker_mesh: None,
            blocker_key: None,
            targets: None,
            #[cfg(not(target_arch = "wasm32"))]
            staging_buf: None,
        })
    }

    fn ensure_procedural_hdri_bg(&mut self, idx: usize) {
        let slot = idx.min(3);
        if self.lighting_bgls[slot].is_some() {
            return;
        }
        let (ibl_w, ibl_h) = self.tier.ibl_resolution;
        let pixels = generate_procedural_hdri(slot as u32, ibl_w, ibl_h);
        let ibl = build_prefiltered_ibl(ibl_w, ibl_h, &pixels, ibl_w, ibl_h);
        let (spec_view, irrad_view) = Self::upload_ibl_textures(
            &self.device,
            &self.queue,
            self.tier.hdr_format,
            &format!("procedural-hdri-{slot}"),
            &ibl,
        );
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
                    resource: BindingResource::TextureView(&spec_view),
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
                    resource: BindingResource::TextureView(&irrad_view),
                },
                BindGroupEntry {
                    binding: 6,
                    resource: BindingResource::Sampler(&self.hdri_sampler),
                },
            ],
        });
        self.lighting_bgls[slot] = Some(bg);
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
        let bg = self.device.create_bind_group(&BindGroupDescriptor {
            label: Some("custom-lighting-tex-bg"),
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
                    resource: BindingResource::TextureView(&custom_view),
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
                    resource: BindingResource::TextureView(&irrad_view),
                },
                BindGroupEntry {
                    binding: 6,
                    resource: BindingResource::Sampler(&self.hdri_sampler),
                },
            ],
        });
        self.custom_hdri_bg = Some(bg);
        Ok(())
    }

    pub fn tier(&self) -> &TierConfig {
        &self.tier
    }

    pub fn max_texture_dimension_2d(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    pub fn loaded_asset_id(&self) -> &str {
        &self.mesh.asset_id
    }

    pub fn current_mesh(&self) -> &FormMesh {
        &self.cpu_mesh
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
            index_count: mesh.indices.len() as u32,
        })
    }

    pub fn set_mesh(&mut self, mesh: &FormMesh) -> Result<(), RenderError> {
        self.mesh = Self::upload_mesh(&self.device, &self.queue, mesh)?;
        self.cpu_mesh = Arc::new(mesh.clone());
        Ok(())
    }

    pub fn set_mesh_shared(&mut self, mesh: Arc<FormMesh>) -> Result<(), RenderError> {
        self.mesh = Self::upload_mesh(&self.device, &self.queue, &mesh)?;
        self.cpu_mesh = mesh;
        Ok(())
    }

    /// Releases transient offscreen render targets and staging buffers while keeping pipelines & mesh resident.
    pub fn release_transient_gpu_memory(&mut self) {
        self.targets = None;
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

    fn ensure_targets(&mut self, width: u32, height: u32) {
        if let Some(ref t) = self.targets {
            if t.width == width && t.height == height {
                return;
            }
        }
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
            format: TextureFormat::R8Unorm,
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
        let terminator_msaa_view = make_msaa_view("terminator-msaa", TextureFormat::R8Unorm);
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

        let resolve_tex = self.device.create_texture(&TextureDescriptor {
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
        let resolve_view = resolve_tex.create_view(&TextureViewDescriptor::default());

        let post_bg = self.device.create_bind_group(&BindGroupDescriptor {
            label: Some("post-bg"),
            layout: &self.post_bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: self.post_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&hdr_view),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureView(&terminator_view),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::Sampler(&self.linear_sampler),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: BindingResource::TextureView(&gizmo_view),
                },
            ],
        });

        self.targets = Some(RenderTargets {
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
            resolve_view,
            post_bg,
        });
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
        if self.mesh.asset_id != state.asset.asset_id {
            if let Some(m) = generate_procedural(&state.asset.asset_id) {
                self.set_mesh(&m)?;
            }
        }

        if state.lighting.shadow_blocker.enabled {
            let b = &state.lighting.shadow_blocker;
            let key = (
                (b.azimuth_deg * 10.0).round() as i32,
                (b.elevation_deg * 10.0).round() as i32,
                (b.size * 100.0).round() as i32,
            );
            if self.blocker_key != Some(key) || self.blocker_mesh.is_none() {
                let cpu_blocker = generate_shadow_blocker(b.azimuth_deg, b.elevation_deg, b.size);
                self.blocker_mesh = Some(Self::upload_mesh(&self.device, &self.queue, &cpu_blocker)?);
                self.blocker_key = Some(key);
            }
        }

        self.ensure_targets(width, height);

        let controller = StateController::new(state.clone());
        let cam_u = controller.build_camera_uniforms(width, height, dpr);
        let rig_u = controller.build_light_rig_uniforms(&self.tier);
        let mat_u = controller.build_material_uniforms();
        let skin_u = skin_override
            .copied()
            .unwrap_or_else(|| controller.build_skinning_uniforms());
        let post_u = controller.build_post_process_uniforms(
            width,
            height,
            transparent_bg,
            output_needs_srgb_encode,
        );

        self.queue.write_buffer(&self.camera_buf, 0, bytes_of(&cam_u));
        self.queue.write_buffer(&self.light_rig_buf, 0, bytes_of(&rig_u));
        self.queue.write_buffer(&self.material_buf, 0, bytes_of(&mat_u));
        self.queue.write_buffer(&self.skinning_buf, 0, bytes_of(&skin_u));
        self.queue.write_buffer(&self.post_buf, 0, bytes_of(&post_u));

        let draw_gizmos = !transparent_bg
            && gizmos.is_some_and(|(front, _)| front.gizmo_meta[0] > 0);
        if let Some((front_u, back_u)) = gizmos {
            if draw_gizmos {
                self.queue.write_buffer(&self.gizmo_front_buf, 0, bytes_of(front_u));
                self.queue.write_buffer(&self.gizmo_back_buf, 0, bytes_of(back_u));
            }
        }

        let use_custom_hdri = matches!(state.lighting.hdri.source, HdriSource::Custom);
        let hdri_idx = (state.lighting.hdri.source.index() as usize).min(3);
        if !use_custom_hdri || self.custom_hdri_bg.is_none() {
            self.ensure_procedural_hdri_bg(if use_custom_hdri { 0 } else { hdri_idx });
        }
        let targets = self.targets.as_ref().expect("ensure_targets populated targets");
        let resolve_target = external_resolve_view.unwrap_or(&targets.resolve_view);

        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor {
                label: Some("formcore-3stage-encoder"),
            });

        // Stage 1: Key Shadow Pass (subject + optional shadow blocker card)
        {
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
            pass.set_bind_group(0, &self.scene_bg, &[]);
            pass.set_vertex_buffer(0, self.mesh.vertex_buf.slice(..));
            pass.set_index_buffer(self.mesh.index_buf.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.mesh.index_count, 0, 0..1);

            if state.lighting.shadow_blocker.enabled {
                if let Some(ref blocker) = self.blocker_mesh {
                    pass.set_bind_group(0, &self.ground_scene_bg, &[]);
                    pass.set_vertex_buffer(0, blocker.vertex_buf.slice(..));
                    pass.set_index_buffer(blocker.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..blocker.index_count, 0, 0..1);
                }
            }
        }

        // Stage 2: Forward HDR + MRT Terminator Pass (subject + optional shadow-receiving ground plane)
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("stage2-forward-pbr-pass"),
                color_attachments: &[
                    Some(RenderPassColorAttachment {
                        view: targets.hdr_msaa_view.as_ref().unwrap_or(&targets.hdr_view),
                        depth_slice: None,
                        resolve_target: targets.hdr_msaa_view.as_ref().map(|_| &targets.hdr_view),
                        ops: Operations {
                            load: LoadOp::Clear(Color::TRANSPARENT),
                            store: StoreOp::Store,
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
                            store: StoreOp::Store,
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
            let lighting_bg = if use_custom_hdri {
                self.custom_hdri_bg
                    .as_ref()
                    .or_else(|| self.lighting_bgls[0].as_ref())
                    .expect("fallback procedural hdri populated")
            } else {
                self.lighting_bgls[hdri_idx]
                    .as_ref()
                    .expect("procedural hdri populated")
            };
            pass.set_pipeline(&self.forward_pipeline);
            pass.set_bind_group(0, &self.scene_bg, &[]);
            pass.set_bind_group(1, lighting_bg, &[]);
            pass.set_vertex_buffer(0, self.mesh.vertex_buf.slice(..));
            pass.set_index_buffer(self.mesh.index_buf.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.mesh.index_count, 0, 0..1);

            if state.asset.ground_plane_enabled {
                pass.set_bind_group(0, &self.ground_scene_bg, &[]);
                pass.set_vertex_buffer(0, self.ground_mesh.vertex_buf.slice(..));
                pass.set_index_buffer(
                    self.ground_mesh.index_buf.slice(..),
                    wgpu::IndexFormat::Uint32,
                );
                pass.draw_indexed(0..self.ground_mesh.index_count, 0, 0..1);
            }
        }

        // Stage 2.5: Diegetic 3D Light Gizmo Overlay Pass (Depth-tested Front solid + Back translucent orb)
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("stage2b-gizmo-overlay-pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: targets.gizmo_msaa_view.as_ref().unwrap_or(&targets.gizmo_view),
                    depth_slice: None,
                    resolve_target: targets.gizmo_msaa_view.as_ref().map(|_| &targets.gizmo_view),
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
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
        let mut encoder = self.encode_3stage_into_view(
            state,
            skin_override,
            gizmos,
            None,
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
            let targets = self.targets.as_ref().expect("ensure_targets populated targets");
            let staging = &self
                .staging_buf
                .as_ref()
                .expect("staging_buf populated")
                .0;
            encoder.copy_texture_to_buffer(
                TexelCopyTextureInfo {
                    texture: &targets.resolve_tex,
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
                            let rgba8 = unpack_padded_rgba8(&mapped, width, height, padded_row);
                            drop(mapped);
                            staging.unmap();
                            Ok(rgba8)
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
        let rgba8 = match readback_res {
            Ok(bytes) => bytes,
            Err(err) => {
                // Drop potentially mapped/poisoned staging buffer on error so next frame allocates cleanly.
                self.staging_buf = None;
                return Err(err);
            }
        };

        Ok(RenderedFrame {
            width,
            height,
            tier_level: self.tier.tier as u32,
            rgba8,
        })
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
