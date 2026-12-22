//! Heliodon (`crates/formcore`) — Shared 3-stage `wgpu 31` + WGSL lighting, form & value core.

pub mod capability;
pub mod color;
pub mod gizmo_controller;
pub mod hand_rig;
pub mod hdri;
pub mod mesh;
pub mod pipeline;
pub mod png_card;
pub mod procedural;
pub mod sampler;
pub mod sss_lut;
pub mod state;
#[cfg(feature = "native-fs")]
pub mod storage;
pub mod textures;
pub mod uniforms;

pub use capability::{
    probe_adapter_tier, select_capability_tier, select_surface_format, CapabilityTier,
    SurfaceSelection, SurfaceTargetProfile, TierConfig,
};
pub use gizmo_controller::{
    effective_orbit_radius, GizmoController, GizmoHoverInfo, GIZMO_ORBIT_RADIUS,
};
pub use hand_rig::{
    evaluate_hand_rig, project_hand_finger_capsules, FingerPoseOverride, HandEvalOutput,
    HandFinger, HandJointId, HandPoseState, HandPresetId, HandRigJoint, HandRigSkeleton,
    ProjectedFingerCapsule,
};
pub use mesh::{FormMesh, FormVertex};
pub use pipeline::{
    aligned_rgba8_bytes_per_row, encode_rgba8_png, pick_pixel_from_rgba8, unpack_padded_rgba8,
    unpack_padded_rgba8_into, FormCoreEngine, HeadlessConfig, PickedPixelResult, RenderError,
    RenderedFrame,
};
pub use png_card::{
    encode_rgba8_png_with_state, inject_png_itxt_state, parse_png_heliodon_state,
    parse_png_heliodon_state_with_fallback, resolve_contact_sheet_cameras,
    HELIODON_PNG_ITXT_KEYWORD, MAX_PNG_ITXT_PAYLOAD_BYTES,
};
pub use procedural::generate_procedural;
pub use sampler::{sample_canvas_rgba8, CanvasSampleResult, SampleError};
pub use state::{GoboMode, HeliodonState, LightColorMode, MaterialPreset, StateController, StateError};
pub use textures::{
    build_gobo_mip_chain_from_png, build_matcap_mip_chain_from_png, build_rgba8_mip_chain,
    cached_builtin_gobo, cached_builtin_matcap, CpuMipLevel, CpuTextureMipChain,
};
