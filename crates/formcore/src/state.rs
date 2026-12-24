//! Cross-platform Heliodon state schema (`contracts/state_schema.json`) and GPU uniform builders.

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::capability::TierConfig;
use crate::color::{
    hex_to_linear_rgb, kelvin_to_linear_rgb, linear_rgb_to_srgb_u8, srgb_u8_to_hex,
};
use crate::hand_rig::HandPoseState;
use crate::uniforms::{
    CameraUniforms, DualQuat, LightGpu, LightRigUniforms, MaterialUniforms, PostProcessUniforms,
    SkinningUniforms, GOBO_MODE_ARCH, GOBO_MODE_BLINDS, GOBO_MODE_CUSTOM, GOBO_MODE_FOLIAGE,
    GOBO_MODE_OFF, GOBO_MODE_WINDOW, IDENTITY_MAT4, LIGHT_FLAG_CASTS_SHADOW, LIGHT_FLAG_ENABLED,
    LIGHT_FLAG_MUTED, LIGHT_FLAG_SOLO, LIGHT_KIND_AREA, LIGHT_KIND_FILL, LIGHT_KIND_KEY,
    LIGHT_KIND_POINT, LIGHT_KIND_RIM, MATERIAL_FLAG_PLANAR_SHADING, MATERIAL_PRESET_CERAMIC,
    MATERIAL_PRESET_CLOTH, MATERIAL_PRESET_CUSTOM, MATERIAL_PRESET_FRESNEL, MATERIAL_PRESET_HAIR,
    MATERIAL_PRESET_MATCAP, MATERIAL_PRESET_MATTE_CLAY, MATERIAL_PRESET_METALLIC,
    MATERIAL_PRESET_SKIN_SSS, MATERIAL_PRESET_TOON, MAX_LIGHTS, POST_OVERLAY_CALIBRATED_GRAY_BG,
    POST_OVERLAY_CALIBRATED_GRAY_FRAME, POST_OVERLAY_FLIP_H, POST_OVERLAY_FORM_VS_CAST_SHADOW,
    POST_OVERLAY_TERMINATOR, REF_FLAG_FILTER_TOO, REF_FLAG_FLIP_H, REF_FLAG_HAS_TEX,
    REF_VIEW_DIPTYCH, REF_VIEW_OFF, REF_VIEW_OVERLAY, REF_VIEW_UNDERLAY,
    RIG_TIER_STATIC_TURNTABLE, TONEMAP_AGX, TONEMAP_NEUTRAL, VALUE_MODE_NOTAN_2T,
    VALUE_MODE_NOTAN_3T, VALUE_MODE_NOTAN_5T, VALUE_MODE_OFF, VALUE_MODE_OKLAB_L,
    VALUE_MODE_REC709, VALUE_MODE_SILHOUETTE,
};

pub const MAX_SCENE_SLOTS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateError {
    InvalidJson(String),
    Validation(String),
    UnknownPreset(String),
}

impl core::fmt::Display for StateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidJson(msg) => write!(f, "JSON parse error: {msg}"),
            Self::Validation(msg) => write!(f, "state validation error: {msg}"),
            Self::UnknownPreset(id) => write!(f, "unknown preset id '{id}'"),
        }
    }
}

impl std::error::Error for StateError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceApp {
    DesktopPc,
    KritaDocker,
    Android,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiMode {
    Simple,
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    DarkStudio,
    EditorialLight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectionMode {
    Perspective,
    Ortho,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HdriSource {
    SoftboxDome,
    NorthLight,
    WarmRim,
    GoldenSky,
    Custom,
}

impl HdriSource {
    pub fn index(self) -> u32 {
        match self {
            Self::SoftboxDome => 0,
            Self::NorthLight => 1,
            Self::WarmRim => 2,
            Self::GoldenSky => 3,
            Self::Custom => 4,
        }
    }

    pub fn from_index(idx: u32) -> Option<Self> {
        match idx {
            0 => Some(Self::SoftboxDome),
            1 => Some(Self::NorthLight),
            2 => Some(Self::WarmRim),
            3 => Some(Self::GoldenSky),
            4 => Some(Self::Custom),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightKind {
    Key,
    Fill,
    Rim,
    Area,
    Point,
}

impl LightKind {
    pub fn gpu_code(self) -> u32 {
        match self {
            Self::Key => LIGHT_KIND_KEY,
            Self::Fill => LIGHT_KIND_FILL,
            Self::Rim => LIGHT_KIND_RIM,
            Self::Area => LIGHT_KIND_AREA,
            Self::Point => LIGHT_KIND_POINT,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialPreset {
    MatteClay,
    SkinSss,
    Metallic,
    Fresnel,
    Custom,
    Toon,
    Hair,
    Cloth,
    Ceramic,
    #[serde(rename = "matcap", alias = "mat_cap")]
    MatCap,
}

impl MaterialPreset {
    pub fn gpu_code(self) -> u32 {
        match self {
            Self::MatteClay => MATERIAL_PRESET_MATTE_CLAY,
            Self::SkinSss => MATERIAL_PRESET_SKIN_SSS,
            Self::Metallic => MATERIAL_PRESET_METALLIC,
            Self::Fresnel => MATERIAL_PRESET_FRESNEL,
            Self::Custom => MATERIAL_PRESET_CUSTOM,
            Self::Toon => MATERIAL_PRESET_TOON,
            Self::Hair => MATERIAL_PRESET_HAIR,
            Self::Cloth => MATERIAL_PRESET_CLOTH,
            Self::Ceramic => MATERIAL_PRESET_CERAMIC,
            Self::MatCap => MATERIAL_PRESET_MATCAP,
        }
    }

    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::MatteClay),
            1 => Some(Self::SkinSss),
            2 => Some(Self::Metallic),
            3 => Some(Self::Fresnel),
            4 => Some(Self::Custom),
            5 => Some(Self::Toon),
            6 => Some(Self::Hair),
            7 => Some(Self::Cloth),
            8 => Some(Self::Ceramic),
            9 => Some(Self::MatCap),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GoboMode {
    #[default]
    Off,
    Window,
    Blinds,
    Foliage,
    Arch,
    Custom,
}

impl GoboMode {
    pub fn gpu_code(self) -> u32 {
        match self {
            Self::Off => GOBO_MODE_OFF,
            Self::Window => GOBO_MODE_WINDOW,
            Self::Blinds => GOBO_MODE_BLINDS,
            Self::Foliage => GOBO_MODE_FOLIAGE,
            Self::Arch => GOBO_MODE_ARCH,
            Self::Custom => GOBO_MODE_CUSTOM,
        }
    }

    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Off),
            1 => Some(Self::Window),
            2 => Some(Self::Blinds),
            3 => Some(Self::Foliage),
            4 => Some(Self::Arch),
            5 => Some(Self::Custom),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TonemapMode {
    Neutral,
    Agx,
}

impl TonemapMode {
    pub fn gpu_code(self) -> u32 {
        match self {
            Self::Neutral => TONEMAP_NEUTRAL,
            Self::Agx => TONEMAP_AGX,
        }
    }

    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Neutral),
            1 => Some(Self::Agx),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueMode {
    Off,
    Rec709,
    Oklab,
    #[serde(rename = "notan_2t", alias = "notan2t")]
    Notan2t,
    #[serde(rename = "notan_3t", alias = "notan3t")]
    Notan3t,
    #[serde(rename = "notan_5t", alias = "notan5t")]
    Notan5t,
    Silhouette,
}

impl ValueMode {
    pub fn gpu_code(self) -> u32 {
        match self {
            Self::Off => VALUE_MODE_OFF,
            Self::Rec709 => VALUE_MODE_REC709,
            Self::Oklab => VALUE_MODE_OKLAB_L,
            Self::Notan2t => VALUE_MODE_NOTAN_2T,
            Self::Notan3t => VALUE_MODE_NOTAN_3T,
            Self::Notan5t => VALUE_MODE_NOTAN_5T,
            Self::Silhouette => VALUE_MODE_SILHOUETTE,
        }
    }

    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Off),
            1 => Some(Self::Rec709),
            2 => Some(Self::Oklab),
            3 => Some(Self::Notan2t),
            4 => Some(Self::Notan3t),
            5 => Some(Self::Notan5t),
            6 => Some(Self::Silhouette),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PerspectiveGridMode {
    #[default]
    Off,
    Horizon,
    #[serde(rename = "grid_1p", alias = "grid1p")]
    Grid1p,
    #[serde(rename = "grid_2p", alias = "grid2p")]
    Grid2p,
}

impl PerspectiveGridMode {
    pub fn gpu_code(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Horizon => 1,
            Self::Grid1p => 2,
            Self::Grid2p => 3,
        }
    }

    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Off),
            1 => Some(Self::Horizon),
            2 => Some(Self::Grid1p),
            3 => Some(Self::Grid2p),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HandSocketKind {
    #[default]
    None,
    Palm,
    Pinch,
}

impl HandSocketKind {
    pub fn to_u32(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Palm => 1,
            Self::Pinch => 2,
        }
    }

    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::None),
            1 => Some(Self::Palm),
            2 => Some(Self::Pinch),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TransformToolMode {
    #[default]
    None,
    Move,
    Rotate,
    Scale,
}

impl TransformToolMode {
    pub fn to_u32(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Move => 1,
            Self::Rotate => 2,
            Self::Scale => 3,
        }
    }

    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::None),
            1 => Some(Self::Move),
            2 => Some(Self::Rotate),
            3 => Some(Self::Scale),
            _ => None,
        }
    }
}

fn default_slot_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneSlotState {
    #[serde(default)]
    pub slot_index: u8,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub asset_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default = "default_slot_scale")]
    pub scale: f32,
    #[serde(default)]
    pub attach_socket: HandSocketKind,
    #[serde(default)]
    pub socket_host_slot: Option<u8>,
}

impl Default for SceneSlotState {
    fn default() -> Self {
        Self {
            slot_index: 0,
            enabled: false,
            asset_id: String::new(),
            label: String::new(),
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: 1.0,
            attach_socket: HandSocketKind::None,
            socket_host_slot: None,
        }
    }
}

impl SceneSlotState {
    /// Local `T * R * S` matrix (`YXZ` Euler order) for this scene slot.
    pub fn local_trs_matrix(&self) -> Mat4 {
        let s = if self.scale.is_finite() {
            self.scale.clamp(0.1, 4.0)
        } else {
            1.0
        };
        let rot = Quat::from_euler(
            EulerRot::YXZ,
            self.rotation_deg[1].to_radians(),
            self.rotation_deg[0].to_radians(),
            self.rotation_deg[2].to_radians(),
        )
        .normalize();
        let pos = Vec3::from_array(self.position);
        let safe_pos = if pos.is_finite() { pos } else { Vec3::ZERO };
        Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, safe_pos)
    }

    pub fn is_identity_trs(&self) -> bool {
        self.position.iter().all(|v| v.abs() < 1e-5)
            && self.rotation_deg.iter().all(|v| v.abs() < 1e-4)
            && (self.scale - 1.0).abs() < 1e-5
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RefViewMode {
    #[default]
    Off,
    Underlay,
    Overlay,
    Diptych,
}

impl RefViewMode {
    pub fn gpu_code(self) -> u32 {
        match self {
            Self::Off => REF_VIEW_OFF,
            Self::Underlay => REF_VIEW_UNDERLAY,
            Self::Overlay => REF_VIEW_OVERLAY,
            Self::Diptych => REF_VIEW_DIPTYCH,
        }
    }

    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Off),
            1 => Some(Self::Underlay),
            2 => Some(Self::Overlay),
            3 => Some(Self::Diptych),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Computes the 3D scene viewport rectangle inside `(view_w, view_h)`.
///
/// In `RefViewMode::Diptych`, the 3D scene renders into the right half
/// `[round(split_pos * view_w) .. view_w]` with a minimum 1px width guard on both halves.
pub fn viewport_3d_rect(
    view_w: u32,
    view_h: u32,
    ref_view_mode: RefViewMode,
    split_pos: f32,
) -> ViewportRect {
    let w = view_w.max(1);
    let h = view_h.max(1);
    if ref_view_mode == RefViewMode::Diptych && w >= 2 {
        let clamped_split = if split_pos.is_finite() {
            split_pos.clamp(0.20, 0.80)
        } else {
            0.5
        };
        let x0 = ((clamped_split * w as f32).round() as u32).clamp(1, w - 1);
        ViewportRect {
            x: x0,
            y: 0,
            w: (w - x0).max(1),
            h,
        }
    } else {
        ViewportRect { x: 0, y: 0, w, h }
    }
}

fn default_false() -> bool {
    false
}

fn default_true() -> bool {
    true
}

fn default_hemi_sky() -> String {
    "#BFD7FF".to_string()
}

fn default_hemi_ground() -> String {
    "#4A3F35".to_string()
}

fn default_hemi_intensity() -> f32 {
    0.35
}

fn default_blocker_az() -> f32 {
    -35.0
}

fn default_blocker_el() -> f32 {
    25.0
}

fn default_blocker_size() -> f32 {
    0.55
}

fn default_sss_scatter_hex() -> String {
    "#E03D24".to_string()
}

fn default_gobo_scale() -> f32 {
    1.0
}

fn default_gobo_softness() -> f32 {
    0.25
}

fn default_toon_steps() -> u32 {
    3
}

fn default_toon_hardness() -> f32 {
    0.85
}

fn default_hair_anisotropy() -> f32 {
    0.75
}

fn default_cloth_sheen() -> f32 {
    0.70
}

fn default_ceramic_clearcoat() -> f32 {
    0.85
}

fn default_loomis_scale() -> f32 {
    1.0
}

fn default_grid_opacity() -> f32 {
    0.28
}

fn default_ref_opacity() -> f32 {
    0.5
}

fn default_ref_split_pos() -> f32 {
    0.5
}

fn default_ref_zoom() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuidesState {
    #[serde(default)]
    pub loomis_guides_enabled: bool,
    #[serde(default)]
    pub loomis_offset_y: f32,
    #[serde(default = "default_loomis_scale")]
    pub loomis_scale: f32,
    #[serde(default)]
    pub perspective_grid_mode: PerspectiveGridMode,
    #[serde(default = "default_grid_opacity")]
    pub grid_opacity: f32,
}

impl Default for GuidesState {
    fn default() -> Self {
        Self {
            loomis_guides_enabled: false,
            loomis_offset_y: 0.0,
            loomis_scale: default_loomis_scale(),
            perspective_grid_mode: PerspectiveGridMode::Off,
            grid_opacity: default_grid_opacity(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReferencePhotoState {
    #[serde(default)]
    pub view_mode: RefViewMode,
    #[serde(default = "default_ref_opacity")]
    pub opacity: f32,
    #[serde(default = "default_ref_split_pos")]
    pub split_pos: f32,
    #[serde(default)]
    pub filter_enabled: bool,
    #[serde(default = "default_true")]
    pub lock_pan_zoom: bool,
    #[serde(default)]
    pub pan_xy: [f32; 2],
    #[serde(default = "default_ref_zoom")]
    pub zoom: f32,
    #[serde(default)]
    pub light_is_rim: bool,
}

impl Default for ReferencePhotoState {
    fn default() -> Self {
        Self {
            view_mode: RefViewMode::Off,
            opacity: default_ref_opacity(),
            split_pos: default_ref_split_pos(),
            filter_enabled: false,
            lock_pan_zoom: true,
            pan_xy: [0.0, 0.0],
            zoom: default_ref_zoom(),
            light_is_rim: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncMeta {
    pub session_id: String,
    pub revision: u64,
    pub updated_at_ms: u64,
    pub source_app: SourceApp,
    pub live_sync_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiState {
    pub mode: UiMode,
    pub theme: Theme,
    pub calibrated_gray_backdrop: bool,
    pub calibrated_gray_frame: bool,
    #[serde(default = "default_true")]
    pub gizmos_visible: bool,
    #[serde(default = "default_false")]
    pub gizmos_auto_hide: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TurntableDeg {
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Euler3 {
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RigPoseDeg {
    pub head: Euler3,
    pub neck: Euler3,
    pub eye_l: Euler3,
    pub eye_r: Euler3,
    pub shoulder_l: Euler3,
    pub shoulder_r: Euler3,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetState {
    pub asset_id: String,
    pub turntable_deg: TurntableDeg,
    pub rig_pose_deg: RigPoseDeg,
    #[serde(default)]
    pub hand_pose: HandPoseState,
    #[serde(default)]
    pub ground_plane_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraSlot {
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub distance: f32,
    pub target: [f32; 3],
    pub projection: ProjectionMode,
    pub focal_length_mm: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraState {
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub distance: f32,
    pub target: [f32; 3],
    pub projection: ProjectionMode,
    pub focal_length_mm: u32,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub slots: [Option<CameraSlot>; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HdriState {
    pub source: HdriSource,
    pub custom_path: Option<String>,
    pub rotation_deg: f32,
    pub intensity: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HemisphereBounceState {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_hemi_sky")]
    pub sky_hex: String,
    #[serde(default = "default_hemi_ground")]
    pub ground_hex: String,
    #[serde(default = "default_hemi_intensity")]
    pub intensity: f32,
}

impl Default for HemisphereBounceState {
    fn default() -> Self {
        Self {
            enabled: false,
            sky_hex: default_hemi_sky(),
            ground_hex: default_hemi_ground(),
            intensity: default_hemi_intensity(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShadowBlockerState {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_blocker_az")]
    pub azimuth_deg: f32,
    #[serde(default = "default_blocker_el")]
    pub elevation_deg: f32,
    #[serde(default = "default_blocker_size")]
    pub size: f32,
}

impl Default for ShadowBlockerState {
    fn default() -> Self {
        Self {
            enabled: false,
            azimuth_deg: default_blocker_az(),
            elevation_deg: default_blocker_el(),
            size: default_blocker_size(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LightColorMode {
    #[default]
    Kelvin,
    Rgb,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LightEntry {
    pub id: String,
    pub kind: LightKind,
    pub azimuth_deg: f32,
    pub elevation_deg: f32,
    pub distance: f32,
    pub intensity: f32,
    pub kelvin: u32,
    #[serde(default)]
    pub color_mode: LightColorMode,
    pub tint_rgb: [f32; 3],
    pub area_size: [f32; 2],
    pub enabled: bool,
    pub muted: bool,
    pub solo: bool,
    pub casts_shadow: bool,
}

impl LightEntry {
    /// Resolves final linear RGB emitted by this light (`kelvin * tint_rgb` in Kelvin mode, pure `tint_rgb` in RGB mode).
    pub fn resolved_linear_rgb(&self) -> [f32; 3] {
        match self.color_mode {
            LightColorMode::Rgb => self.tint_rgb,
            LightColorMode::Kelvin => {
                let k_rgb = kelvin_to_linear_rgb(self.kelvin);
                [
                    k_rgb[0] * self.tint_rgb[0],
                    k_rgb[1] * self.tint_rgb[1],
                    k_rgb[2] * self.tint_rgb[2],
                ]
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LightingState {
    pub exposure_ev: f32,
    pub active_preset_id: Option<String>,
    pub hdri: HdriState,
    pub lights: Vec<LightEntry>,
    #[serde(default)]
    pub hemisphere: HemisphereBounceState,
    #[serde(default)]
    pub shadow_blocker: ShadowBlockerState,
    #[serde(default)]
    pub gobo_mode: GoboMode,
    #[serde(default = "default_gobo_scale")]
    pub gobo_scale: f32,
    #[serde(default)]
    pub gobo_rotation_deg: f32,
    #[serde(default = "default_gobo_softness")]
    pub gobo_softness: f32,
    #[serde(default)]
    pub gobo_asset_id: Option<String>,
    #[serde(default)]
    pub warm_key_cool_bounce_lock: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialState {
    pub preset: MaterialPreset,
    pub albedo_srgb: String,
    pub roughness: f32,
    pub metallic: f32,
    pub sss_weight: f32,
    pub fresnel_rim_weight: f32,
    #[serde(default)]
    pub planar_shading: bool,
    #[serde(default = "default_sss_scatter_hex")]
    pub sss_scatter_hex: String,
    #[serde(default = "default_toon_steps")]
    pub toon_steps: u32,
    #[serde(default = "default_toon_hardness")]
    pub toon_hardness: f32,
    #[serde(default)]
    pub matcap_preset_id: u32,
    #[serde(default)]
    pub matcap_asset_id: Option<String>,
    #[serde(default = "default_hair_anisotropy")]
    pub hair_anisotropy: f32,
    #[serde(default = "default_cloth_sheen")]
    pub cloth_sheen: f32,
    #[serde(default = "default_ceramic_clearcoat")]
    pub ceramic_clearcoat: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValueStudyState {
    pub tonemap: TonemapMode,
    pub value_mode: ValueMode,
    pub notan_threshold_bias: f32,
    pub terminator_enabled: bool,
    pub terminator_color_hex: String,
    pub squint_enabled: bool,
    pub squint_amount: f32,
    #[serde(default)]
    pub form_vs_cast_shadow_mode: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasSampleState {
    pub active: bool,
    pub auto_apply: bool,
    pub key_hex: String,
    pub mid_hex: String,
    pub shadow_hex: String,
    pub estimated_kelvin: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeliodonState {
    pub schema_version: u32,
    pub sync_meta: SyncMeta,
    pub ui: UiState,
    pub asset: AssetState,
    pub camera: CameraState,
    pub lighting: LightingState,
    pub material: MaterialState,
    pub value_study: ValueStudyState,
    pub canvas_sample: CanvasSampleState,
    #[serde(default)]
    pub guides: GuidesState,
    #[serde(default)]
    pub reference: ReferencePhotoState,
    #[serde(default)]
    pub scene_slots: Vec<SceneSlotState>,
    #[serde(default)]
    pub active_slot: u8,
    #[serde(default)]
    pub transform_mode: TransformToolMode,
}

impl Default for HeliodonState {
    fn default() -> Self {
        Self {
            schema_version: 1,
            sync_meta: SyncMeta {
                session_id: Uuid::new_v4().to_string(),
                revision: 0,
                updated_at_ms: 0,
                source_app: SourceApp::DesktopPc,
                live_sync_enabled: false,
            },
            ui: UiState {
                mode: UiMode::Simple,
                theme: Theme::DarkStudio,
                calibrated_gray_backdrop: false,
                calibrated_gray_frame: false,
                gizmos_visible: true,
                gizmos_auto_hide: false,
            },
            asset: AssetState {
                asset_id: "proc_sphere".to_string(),
                turntable_deg: TurntableDeg::default(),
                rig_pose_deg: RigPoseDeg::default(),
                hand_pose: HandPoseState::default(),
                ground_plane_enabled: false,
            },
            camera: CameraState {
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                distance: 5.2,
                target: [0.0, 0.0, 0.0],
                projection: ProjectionMode::Perspective,
                focal_length_mm: 85,
                locked: false,
                flip_h: false,
                slots: [None, None, None],
            },
            lighting: LightingState {
                exposure_ev: 0.0,
                active_preset_id: Some("classic_rembrandt".to_string()),
                hdri: HdriState {
                    source: HdriSource::NorthLight,
                    custom_path: None,
                    rotation_deg: 0.0,
                    intensity: 0.35,
                },
                lights: vec![LightEntry {
                    id: "key_1".to_string(),
                    kind: LightKind::Key,
                    azimuth_deg: 45.0,
                    elevation_deg: 42.0,
                    distance: 2.5,
                    intensity: 2.8,
                    kelvin: 5200,
                    color_mode: LightColorMode::Kelvin,
                    tint_rgb: [1.0, 1.0, 1.0],
                    area_size: [1.2, 1.2],
                    enabled: true,
                    muted: false,
                    solo: false,
                    casts_shadow: true,
                }],
                hemisphere: HemisphereBounceState::default(),
                shadow_blocker: ShadowBlockerState::default(),
                gobo_mode: GoboMode::Off,
                gobo_scale: default_gobo_scale(),
                gobo_rotation_deg: 0.0,
                gobo_softness: default_gobo_softness(),
                gobo_asset_id: None,
                warm_key_cool_bounce_lock: false,
            },
            material: MaterialState {
                preset: MaterialPreset::MatteClay,
                albedo_srgb: "#C4B9AD".to_string(),
                roughness: 0.88,
                metallic: 0.0,
                sss_weight: 0.0,
                fresnel_rim_weight: 0.0,
                planar_shading: false,
                sss_scatter_hex: default_sss_scatter_hex(),
                toon_steps: default_toon_steps(),
                toon_hardness: default_toon_hardness(),
                matcap_preset_id: 0,
                matcap_asset_id: None,
                hair_anisotropy: default_hair_anisotropy(),
                cloth_sheen: default_cloth_sheen(),
                ceramic_clearcoat: default_ceramic_clearcoat(),
            },
            value_study: ValueStudyState {
                tonemap: TonemapMode::Agx,
                value_mode: ValueMode::Off,
                notan_threshold_bias: 0.0,
                terminator_enabled: false,
                terminator_color_hex: "#4F7DF8".to_string(),
                squint_enabled: false,
                squint_amount: 0.65,
                form_vs_cast_shadow_mode: false,
            },
            canvas_sample: CanvasSampleState {
                active: false,
                auto_apply: true,
                key_hex: "#E6DFD5".to_string(),
                mid_hex: "#8A8279".to_string(),
                shadow_hex: "#2B2C33".to_string(),
                estimated_kelvin: 5500,
            },
            guides: GuidesState::default(),
            reference: ReferencePhotoState::default(),
            scene_slots: Vec::new(),
            active_slot: 0,
            transform_mode: TransformToolMode::None,
        }
    }
}

/// Resolves logical `asset_id` against procedural primitives and available user assets,
/// falling back cleanly per `assets/manifest.json` (`asaro_head -> proc_planar_head`,
/// `portrait_bust_neutral`/`figure_mannequin -> proc_bust_proxy`, else `proc_sphere`).
pub fn resolve_asset_id_with_fallback(
    asset_id: &str,
    available_user_assets: &[String],
) -> String {
    if matches!(
        asset_id,
        "proc_sphere"
            | "proc_planar_head"
            | "proc_bust_proxy"
            | "proc_cylinder"
            | "proc_box"
            | "proc_cone"
            | "proc_torus"
            | "proc_cluster"
            | "prop_pen"
            | "prop_sphere"
            | "prop_cup"
            | "hand_right"
            | "model1"
            | "model2"
            | "model3"
            | "model4"
            | "model5"
    ) || available_user_assets.iter().any(|id| id == asset_id)
    {
        return asset_id.to_string();
    }
    match asset_id {
        "asaro_head" => "proc_planar_head".to_string(),
        "portrait_bust_neutral" | "figure_mannequin" => "proc_bust_proxy".to_string(),
        _ => "proc_sphere".to_string(),
    }
}

/// Computes complementary bounce/fill color temperature (Kelvin) for a given Key Kelvin.
pub fn complementary_bounce_kelvin(key_kelvin: u32) -> u32 {
    let k = key_kelvin.clamp(1800, 12000) as f32;
    let out = if k <= 5500.0 {
        5500.0 + (5500.0 - k) * 0.78
    } else {
        5500.0 - (k - 5500.0) * 0.85
    };
    out.round().clamp(2200.0, 10500.0) as u32
}

/// Returns true iff `id` is a safe logical asset identifier (`[A-Za-z0-9_-]+`, 1..=128 chars).
pub fn is_valid_logical_asset_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Sanitizes an arbitrary filename stem into a valid logical `asset_id`.
pub fn sanitize_asset_id(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(128)
        .collect();
    if out.is_empty() {
        out.push_str("imported_asset");
    }
    out
}

fn validate_hex_6(hex: &str, field: &str) -> Result<(), StateError> {
    let b = hex.as_bytes();
    if b.len() != 7 || b[0] != b'#' || !b[1..].iter().all(|c| c.is_ascii_hexdigit()) {
        return Err(StateError::Validation(format!(
            "{field} must match ^#[0-9A-Fa-f]{{6}}$, got '{hex}'"
        )));
    }
    Ok(())
}

fn check_range(val: f32, min: f32, max: f32, field: &str) -> Result<(), StateError> {
    if !val.is_finite() || val < min || val > max {
        return Err(StateError::Validation(format!(
            "{field} must be within [{min}, {max}], got {val}"
        )));
    }
    Ok(())
}

fn check_range_idx(
    val: f32,
    min: f32,
    max: f32,
    prefix: &str,
    idx: usize,
    suffix: &str,
) -> Result<(), StateError> {
    if !val.is_finite() || val < min || val > max {
        return Err(StateError::Validation(format!(
            "{prefix}[{idx}].{suffix} must be within [{min}, {max}], got {val}"
        )));
    }
    Ok(())
}

fn check_range_named(
    val: f32,
    min: f32,
    max: f32,
    prefix: &str,
    name: &str,
    suffix: &str,
) -> Result<(), StateError> {
    if !val.is_finite() || val < min || val > max {
        return Err(StateError::Validation(format!(
            "{prefix}.{name}.{suffix} must be within [{min}, {max}], got {val}"
        )));
    }
    Ok(())
}

impl CameraState {
    pub fn validate(&self) -> Result<(), StateError> {
        if !self.yaw_deg.is_finite() {
            return Err(StateError::Validation("camera.yaw_deg must be finite".into()));
        }
        check_range(self.pitch_deg, -89.0, 89.0, "camera.pitch_deg")?;
        if !self.distance.is_finite() || self.distance <= 0.1 || self.distance > 50.0 {
            return Err(StateError::Validation(format!(
                "camera.distance must be in (0.1, 50.0], got {}",
                self.distance
            )));
        }
        if !matches!(self.focal_length_mm, 24 | 35 | 50 | 85 | 135) {
            return Err(StateError::Validation(format!(
                "camera.focal_length_mm must be 24|35|50|85|135, got {}",
                self.focal_length_mm
            )));
        }
        Ok(())
    }
}

impl LightingState {
    pub fn validate(&self) -> Result<(), StateError> {
        check_range(self.exposure_ev, -6.0, 6.0, "lighting.exposure_ev")?;
        check_range(self.hdri.rotation_deg, 0.0, 360.0, "lighting.hdri.rotation_deg")?;
        check_range(self.hdri.intensity, 0.0, 5.0, "lighting.hdri.intensity")?;

        if self.lights.is_empty() || self.lights.len() > MAX_LIGHTS {
            return Err(StateError::Validation(format!(
                "lighting.lights length must be 1..={MAX_LIGHTS}, got {}",
                self.lights.len()
            )));
        }
        for (i, l) in self.lighting_lights_iter().enumerate() {
            if l.id.trim().is_empty() {
                return Err(StateError::Validation(format!("lights[{i}].id cannot be empty")));
            }
            check_range_idx(l.azimuth_deg, -180.0, 180.0, "lights", i, "azimuth_deg")?;
            check_range_idx(l.elevation_deg, -90.0, 90.0, "lights", i, "elevation_deg")?;
            if !l.distance.is_finite() || l.distance <= 0.1 || l.distance > 50.0 {
                return Err(StateError::Validation(format!(
                    "lights[{i}].distance must be in (0.1, 50.0]"
                )));
            }
            check_range_idx(l.intensity, 0.0, 20.0, "lights", i, "intensity")?;
            if !(1800..=12000).contains(&l.kelvin) {
                return Err(StateError::Validation(format!(
                    "lights[{i}].kelvin must be 1800..=12000, got {}",
                    l.kelvin
                )));
            }
            for ch in l.tint_rgb {
                check_range_idx(ch, 0.0, 1.0, "lights", i, "tint_rgb")?;
            }
            for dim in l.area_size {
                if !dim.is_finite() || dim <= 0.0 || dim > 20.0 {
                    return Err(StateError::Validation(format!(
                        "lights[{i}].area_size must be in (0.0, 20.0]"
                    )));
                }
            }
        }

        validate_hex_6(&self.hemisphere.sky_hex, "lighting.hemisphere.sky_hex")?;
        validate_hex_6(&self.hemisphere.ground_hex, "lighting.hemisphere.ground_hex")?;
        check_range(
            self.hemisphere.intensity,
            0.0,
            3.0,
            "lighting.hemisphere.intensity",
        )?;
        check_range(
            self.shadow_blocker.azimuth_deg,
            -180.0,
            180.0,
            "lighting.shadow_blocker.azimuth_deg",
        )?;
        check_range(
            self.shadow_blocker.elevation_deg,
            -90.0,
            90.0,
            "lighting.shadow_blocker.elevation_deg",
        )?;
        check_range(
            self.shadow_blocker.size,
            0.1,
            3.0,
            "lighting.shadow_blocker.size",
        )?;
        check_range(self.gobo_scale, 0.25, 4.0, "lighting.gobo_scale")?;
        check_range(
            self.gobo_rotation_deg,
            -360.0,
            360.0,
            "lighting.gobo_rotation_deg",
        )?;
        check_range(self.gobo_softness, 0.0, 1.0, "lighting.gobo_softness")?;
        if let Some(ref gobo_id) = self.gobo_asset_id {
            if !is_valid_logical_asset_id(gobo_id) {
                return Err(StateError::Validation(format!(
                    "lighting.gobo_asset_id must match [A-Za-z0-9_-]{{1,128}}, got '{gobo_id}'"
                )));
            }
        }
        Ok(())
    }

    #[inline]
    fn lighting_lights_iter(&self) -> std::slice::Iter<'_, LightEntry> {
        self.lights.iter()
    }
}

impl MaterialState {
    pub fn validate(&self) -> Result<(), StateError> {
        validate_hex_6(&self.albedo_srgb, "material.albedo_srgb")?;
        validate_hex_6(&self.sss_scatter_hex, "material.sss_scatter_hex")?;
        check_range(self.roughness, 0.04, 1.0, "material.roughness")?;
        check_range(self.metallic, 0.0, 1.0, "material.metallic")?;
        check_range(self.sss_weight, 0.0, 1.0, "material.sss_weight")?;
        check_range(self.fresnel_rim_weight, 0.0, 1.0, "material.fresnel_rim_weight")?;
        if !(2..=6).contains(&self.toon_steps) {
            return Err(StateError::Validation(format!(
                "material.toon_steps must be 2..=6, got {}",
                self.toon_steps
            )));
        }
        check_range(self.toon_hardness, 0.0, 1.0, "material.toon_hardness")?;
        if self.matcap_preset_id > 4 {
            return Err(StateError::Validation(format!(
                "material.matcap_preset_id must be 0..=4, got {}",
                self.matcap_preset_id
            )));
        }
        if let Some(ref matcap_id) = self.matcap_asset_id {
            if !is_valid_logical_asset_id(matcap_id) {
                return Err(StateError::Validation(format!(
                    "material.matcap_asset_id must match [A-Za-z0-9_-]{{1,128}}, got '{matcap_id}'"
                )));
            }
        }
        check_range(self.hair_anisotropy, 0.0, 1.0, "material.hair_anisotropy")?;
        check_range(self.cloth_sheen, 0.0, 1.0, "material.cloth_sheen")?;
        check_range(
            self.ceramic_clearcoat,
            0.0,
            1.0,
            "material.ceramic_clearcoat",
        )?;
        Ok(())
    }
}

impl ValueStudyState {
    pub fn validate(&self) -> Result<(), StateError> {
        check_range(
            self.notan_threshold_bias,
            -0.5,
            0.5,
            "value_study.notan_threshold_bias",
        )?;
        validate_hex_6(
            &self.terminator_color_hex,
            "value_study.terminator_color_hex",
        )?;
        check_range(self.squint_amount, 0.0, 1.0, "value_study.squint_amount")?;
        Ok(())
    }
}

impl GuidesState {
    pub fn validate(&self) -> Result<(), StateError> {
        check_range(self.loomis_offset_y, -0.5, 0.5, "guides.loomis_offset_y")?;
        check_range(self.loomis_scale, 0.5, 1.6, "guides.loomis_scale")?;
        check_range(self.grid_opacity, 0.0, 1.0, "guides.grid_opacity")?;
        Ok(())
    }
}

impl ReferencePhotoState {
    pub fn validate(&self) -> Result<(), StateError> {
        check_range(self.opacity, 0.0, 1.0, "reference.opacity")?;
        check_range(self.split_pos, 0.20, 0.80, "reference.split_pos")?;
        check_range(self.pan_xy[0], -2.0, 2.0, "reference.pan_xy[0]")?;
        check_range(self.pan_xy[1], -2.0, 2.0, "reference.pan_xy[1]")?;
        check_range(self.zoom, 0.25, 4.0, "reference.zoom")?;
        Ok(())
    }
}

impl HeliodonState {
    pub fn from_json_str(json: &str) -> Result<Self, StateError> {
        let state: Self =
            serde_json::from_str(json).map_err(|e| StateError::InvalidJson(e.to_string()))?;
        state.validate()?;
        Ok(state)
    }

    pub fn to_json_string(&self) -> Result<String, StateError> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(|e| StateError::InvalidJson(e.to_string()))
    }

    /// Validates all constraints declared in `contracts/state_schema.json`.
    pub fn validate(&self) -> Result<(), StateError> {
        if self.schema_version != 1 {
            return Err(StateError::Validation(format!(
                "schema_version must be 1, got {}",
                self.schema_version
            )));
        }
        if Uuid::parse_str(&self.sync_meta.session_id).is_err() {
            return Err(StateError::Validation(format!(
                "sync_meta.session_id must be a valid UUID, got '{}'",
                self.sync_meta.session_id
            )));
        }
        if !is_valid_logical_asset_id(&self.asset.asset_id) {
            return Err(StateError::Validation(format!(
                "asset.asset_id must match [A-Za-z0-9_-]{{1,128}}, got '{}'",
                self.asset.asset_id
            )));
        }

        check_range(self.asset.turntable_deg.yaw, -180.0, 180.0, "asset.turntable_deg.yaw")?;
        check_range(self.asset.turntable_deg.pitch, -90.0, 90.0, "asset.turntable_deg.pitch")?;
        check_range(self.asset.turntable_deg.roll, -180.0, 180.0, "asset.turntable_deg.roll")?;

        for (name, e) in [
            ("head", self.asset.rig_pose_deg.head),
            ("neck", self.asset.rig_pose_deg.neck),
            ("eye_l", self.asset.rig_pose_deg.eye_l),
            ("eye_r", self.asset.rig_pose_deg.eye_r),
            ("shoulder_l", self.asset.rig_pose_deg.shoulder_l),
            ("shoulder_r", self.asset.rig_pose_deg.shoulder_r),
        ] {
            check_range_named(e.yaw, -180.0, 180.0, "rig_pose_deg", name, "yaw")?;
            check_range_named(e.pitch, -180.0, 180.0, "rig_pose_deg", name, "pitch")?;
            check_range_named(e.roll, -180.0, 180.0, "rig_pose_deg", name, "roll")?;
        }
        self.asset.hand_pose.validate()?;
        self.camera.validate()?;
        self.lighting.validate()?;
        self.material.validate()?;
        self.value_study.validate()?;
        self.guides.validate()?;
        self.reference.validate()?;

        validate_hex_6(&self.canvas_sample.key_hex, "canvas_sample.key_hex")?;
        validate_hex_6(&self.canvas_sample.mid_hex, "canvas_sample.mid_hex")?;
        validate_hex_6(&self.canvas_sample.shadow_hex, "canvas_sample.shadow_hex")?;
        if !(1800..=12000).contains(&self.canvas_sample.estimated_kelvin) {
            return Err(StateError::Validation(
                "canvas_sample.estimated_kelvin must be 1800..=12000".into(),
            ));
        }
        if self.active_slot as usize >= MAX_SCENE_SLOTS {
            return Err(StateError::Validation(format!(
                "active_slot must be 0..={}, got {}",
                MAX_SCENE_SLOTS - 1,
                self.active_slot
            )));
        }
        if self.scene_slots.len() > MAX_SCENE_SLOTS {
            return Err(StateError::Validation(format!(
                "scene_slots length must be <= {MAX_SCENE_SLOTS}, got {}",
                self.scene_slots.len()
            )));
        }
        for (i, slot) in self.scene_slots.iter().enumerate() {
            if slot.slot_index as usize >= MAX_SCENE_SLOTS {
                return Err(StateError::Validation(format!(
                    "scene_slots[{i}].slot_index must be 0..={}, got {}",
                    MAX_SCENE_SLOTS - 1,
                    slot.slot_index
                )));
            }
            if slot.enabled && !is_valid_logical_asset_id(&slot.asset_id) {
                return Err(StateError::Validation(format!(
                    "scene_slots[{i}].asset_id must match [A-Za-z0-9_-]{{1,128}}, got '{}'",
                    slot.asset_id
                )));
            }
            for a in 0..3 {
                check_range_idx(slot.position[a], -20.0, 20.0, "scene_slots", i, "position")?;
                check_range_idx(
                    slot.rotation_deg[a],
                    -360.0,
                    360.0,
                    "scene_slots",
                    i,
                    "rotation_deg",
                )?;
            }
            check_range_idx(slot.scale, 0.1, 4.0, "scene_slots", i, "scale")?;
            if let Some(host) = slot.socket_host_slot {
                if host as usize >= MAX_SCENE_SLOTS || host == slot.slot_index {
                    return Err(StateError::Validation(format!(
                        "scene_slots[{i}].socket_host_slot invalid: {host}"
                    )));
                }
            }
        }
        Ok(())
    }

    /// Resolves canonical 4-slot scene array, automatically mapping legacy `v0.1.x`/`v0.2.0`
    /// single-asset states onto Slot 0 (`enabled: true`).
    pub fn resolved_scene_slots(&self) -> [SceneSlotState; MAX_SCENE_SLOTS] {
        let mut out: [SceneSlotState; MAX_SCENE_SLOTS] = std::array::from_fn(|i| SceneSlotState {
            slot_index: i as u8,
            enabled: false,
            asset_id: String::new(),
            label: String::new(),
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: 1.0,
            attach_socket: HandSocketKind::None,
            socket_host_slot: None,
        });
        if self.scene_slots.is_empty() {
            out[0].enabled = true;
            out[0].asset_id = self.asset.asset_id.clone();
            return out;
        }
        for (i, slot) in self.scene_slots.iter().take(MAX_SCENE_SLOTS).enumerate() {
            let idx = (slot.slot_index as usize).min(MAX_SCENE_SLOTS - 1);
            let target_idx = if out[idx].enabled && i != idx { i } else { idx };
            let mut s = slot.clone();
            s.slot_index = target_idx as u8;
            if target_idx == 0 && s.enabled && s.asset_id.is_empty() {
                s.asset_id = self.asset.asset_id.clone();
            }
            out[target_idx] = s;
        }
        if !out.iter().any(|s| s.enabled) && !self.asset.asset_id.is_empty() {
            out[0].enabled = true;
            out[0].asset_id = self.asset.asset_id.clone();
        }
        out
    }

    /// Materializes `self.scene_slots` as a 4-element vector when mutating multi-slot state.
    pub fn ensure_scene_slots(&mut self) -> &mut Vec<SceneSlotState> {
        if self.scene_slots.len() != MAX_SCENE_SLOTS {
            let resolved = self.resolved_scene_slots();
            self.scene_slots = resolved.into_iter().collect();
        } else {
            for (i, s) in self.scene_slots.iter_mut().enumerate() {
                s.slot_index = i as u8;
            }
        }
        &mut self.scene_slots
    }

    /// Keeps legacy `asset.asset_id` synchronized with Slot 0 (or first enabled slot).
    pub fn sync_slot0_to_legacy_asset(&mut self) {
        if let Some(s0) = self.scene_slots.first() {
            if s0.enabled && !s0.asset_id.is_empty() {
                self.asset.asset_id = s0.asset_id.clone();
            } else if let Some(first_active) = self
                .scene_slots
                .iter()
                .find(|s| s.enabled && !s.asset_id.is_empty())
            {
                self.asset.asset_id = first_active.asset_id.clone();
            }
        }
    }

    pub fn enabled_slot_count(&self) -> usize {
        self.resolved_scene_slots()
            .iter()
            .filter(|s| s.enabled && !s.asset_id.is_empty())
            .count()
    }

    pub fn turntable_matrix(&self) -> Mat4 {
        let tt = &self.asset.turntable_deg;
        let q = Quat::from_euler(
            EulerRot::YXZ,
            tt.yaw.to_radians(),
            tt.pitch.to_radians(),
            tt.roll.to_radians(),
        )
        .normalize();
        Mat4::from_quat(q)
    }

    /// Applies one of the 5 classic lighting presets declared in `assets/manifest.json`.
    pub fn apply_classic_preset(&mut self, preset_id: &str) -> Result<(), StateError> {
        let (az, el, intensity, kelvin, hdri, hdri_int) = match preset_id {
            "classic_rembrandt" => (45.0, 42.0, 2.8, 5200, HdriSource::NorthLight, 0.35),
            "classic_loop" => (32.0, 28.0, 2.6, 5500, HdriSource::SoftboxDome, 0.38),
            "classic_split" => (88.0, 8.0, 3.0, 4800, HdriSource::WarmRim, 0.30),
            "classic_butterfly" => (0.0, 50.0, 2.7, 5500, HdriSource::SoftboxDome, 0.38),
            "classic_rim_drama" => (-140.0, 26.0, 3.4, 6400, HdriSource::WarmRim, 0.28),
            _ => return Err(StateError::UnknownPreset(preset_id.to_string())),
        };

        if self.lighting.lights.is_empty() {
            self.lighting.lights.push(LightEntry {
                id: "key_1".to_string(),
                kind: LightKind::Key,
                azimuth_deg: az,
                elevation_deg: el,
                distance: 2.5,
                intensity,
                kelvin,
                color_mode: LightColorMode::Kelvin,
                tint_rgb: [1.0, 1.0, 1.0],
                area_size: [1.2, 1.2],
                enabled: true,
                muted: false,
                solo: false,
                casts_shadow: true,
            });
        } else {
            let key = &mut self.lighting.lights[0];
            key.kind = LightKind::Key;
            key.azimuth_deg = az;
            key.elevation_deg = el;
            key.intensity = intensity;
            key.kelvin = kelvin;
            key.color_mode = LightColorMode::Kelvin;
            key.tint_rgb = [1.0, 1.0, 1.0];
            key.enabled = true;
            key.muted = false;
            key.casts_shadow = true;
        }
        self.lighting.active_preset_id = Some(preset_id.to_string());
        self.lighting.hdri.source = hdri;
        self.lighting.hdri.intensity = hdri_int;
        self.sync_warm_key_cool_bounce();
        Ok(())
    }

    /// Synchronizes Hemisphere sky/ground and Fill light temperature to complement Key Kelvin
    /// whenever `warm_key_cool_bounce_lock` is enabled.
    pub fn sync_warm_key_cool_bounce(&mut self) {
        if !self.lighting.warm_key_cool_bounce_lock {
            return;
        }
        let key_kelvin = self
            .lighting
            .lights
            .first()
            .map(|l| l.kelvin)
            .unwrap_or(5200);
        let bounce_kelvin = complementary_bounce_kelvin(key_kelvin);
        let sky_lin = kelvin_to_linear_rgb(bounce_kelvin);
        let ground_lin = [sky_lin[0] * 0.25, sky_lin[1] * 0.25, sky_lin[2] * 0.25];
        self.lighting.hemisphere.enabled = true;
        self.lighting.hemisphere.sky_hex = srgb_u8_to_hex(linear_rgb_to_srgb_u8(sky_lin));
        self.lighting.hemisphere.ground_hex = srgb_u8_to_hex(linear_rgb_to_srgb_u8(ground_lin));
        for l in &mut self.lighting.lights {
            if l.kind == LightKind::Fill {
                l.kelvin = bounce_kelvin;
                l.color_mode = LightColorMode::Kelvin;
                l.tint_rgb = [1.0, 1.0, 1.0];
            }
        }
    }
}

/// Spherical `(azimuth_deg, elevation_deg)` -> unit vector pointing *toward* the light source.
pub fn spherical_to_dir(azimuth_deg: f32, elevation_deg: f32) -> Vec3 {
    let az = azimuth_deg.to_radians();
    let el = elevation_deg.to_radians();
    Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).normalize()
}

const MAX_UNDO_HISTORY: usize = 64;

/// Manages `HeliodonState` mutations, dirty tracking, gesture-coalesced Undo/Redo, and GPU uniform packing.
#[derive(Debug, Clone)]
pub struct StateController {
    state: HeliodonState,
    dirty: bool,
    undo_stack: Vec<HeliodonState>,
    redo_stack: Vec<HeliodonState>,
    gesture_baseline: Option<HeliodonState>,
}

impl Default for StateController {
    fn default() -> Self {
        Self::new(HeliodonState::default())
    }
}

impl StateController {
    pub fn new(state: HeliodonState) -> Self {
        Self {
            state,
            dirty: true,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            gesture_baseline: None,
        }
    }

    pub fn state(&self) -> &HeliodonState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut HeliodonState {
        self.dirty = true;
        &mut self.state
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn take_dirty(&mut self) -> bool {
        let was = self.dirty;
        self.dirty = false;
        was
    }

    /// Snapshots state before a discrete action (only when not inside a continuous drag gesture).
    pub fn push_undo_checkpoint(&mut self) {
        if self.gesture_baseline.is_some() {
            return;
        }
        if self.undo_stack.last().is_some_and(|prev| *prev == self.state) {
            return;
        }
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.state.clone());
        self.redo_stack.clear();
    }

    /// Begins a continuous drag/scrub gesture so all intermediate updates coalesce into 1 Undo entry.
    pub fn begin_gesture(&mut self) {
        if self.gesture_baseline.is_none() {
            self.gesture_baseline = Some(self.state.clone());
        }
    }

    /// Commits a continuous drag/scrub gesture as a single Undo snapshot if state changed.
    pub fn commit_gesture(&mut self) {
        if let Some(baseline) = self.gesture_baseline.take() {
            if baseline != self.state {
                if self.undo_stack.len() >= MAX_UNDO_HISTORY {
                    self.undo_stack.remove(0);
                }
                self.undo_stack.push(baseline);
                self.redo_stack.clear();
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        self.commit_gesture();
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        if self.redo_stack.len() >= MAX_UNDO_HISTORY {
            self.redo_stack.remove(0);
        }
        self.redo_stack.push(self.state.clone());
        self.state = prev;
        self.dirty = true;
        true
    }

    pub fn redo(&mut self) -> bool {
        self.commit_gesture();
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.state.clone());
        self.state = next;
        self.dirty = true;
        true
    }

    pub fn save_camera_slot(&mut self, slot_idx: usize) -> bool {
        if slot_idx >= 3 {
            return false;
        }
        self.push_undo_checkpoint();
        let cam = &self.state.camera;
        self.state.camera.slots[slot_idx] = Some(CameraSlot {
            yaw_deg: cam.yaw_deg,
            pitch_deg: cam.pitch_deg,
            distance: cam.distance,
            target: cam.target,
            projection: cam.projection,
            focal_length_mm: cam.focal_length_mm,
        });
        true
    }

    pub fn recall_camera_slot(&mut self, slot_idx: usize) -> bool {
        if slot_idx >= 3 {
            return false;
        }
        let Some(slot) = self.state.camera.slots[slot_idx].clone() else {
            return false;
        };
        self.push_undo_checkpoint();
        self.state.camera.yaw_deg = slot.yaw_deg;
        self.state.camera.pitch_deg = slot.pitch_deg;
        self.state.camera.distance = slot.distance;
        self.state.camera.target = slot.target;
        self.state.camera.projection = slot.projection;
        self.state.camera.focal_length_mm = slot.focal_length_mm;
        self.dirty = true;
        true
    }

    pub fn apply_json(&mut self, json_utf8: &str) -> Result<(), StateError> {
        let parsed = HeliodonState::from_json_str(json_utf8)?;
        self.push_undo_checkpoint();
        self.state = parsed;
        self.dirty = true;
        Ok(())
    }

    pub fn export_json(&self) -> Result<String, StateError> {
        self.state.to_json_string()
    }

    pub fn orbit_camera(&mut self, delta_yaw_rad: f32, delta_pitch_rad: f32) {
        if self.state.camera.locked {
            return;
        }
        self.state.camera.yaw_deg += delta_yaw_rad.to_degrees();
        self.state.camera.pitch_deg =
            (self.state.camera.pitch_deg + delta_pitch_rad.to_degrees()).clamp(-89.0, 89.0);
        self.dirty = true;
    }

    pub fn zoom_camera(&mut self, delta_zoom: f32) {
        if self.state.camera.locked {
            return;
        }
        self.state.camera.distance = (self.state.camera.distance - delta_zoom).clamp(0.35, 25.0);
        self.dirty = true;
    }

    pub fn pan_camera(&mut self, delta_x: f32, delta_y: f32) {
        if self.state.camera.locked {
            return;
        }
        let yaw = self.state.camera.yaw_deg.to_radians();
        let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let up = Vec3::Y;
        let offset = right * delta_x + up * delta_y;
        self.state.camera.target[0] += offset.x;
        self.state.camera.target[1] += offset.y;
        self.state.camera.target[2] += offset.z;
        self.dirty = true;
    }

    pub fn reset_camera(&mut self) {
        self.push_undo_checkpoint();
        let slots = self.state.camera.slots.clone();
        let def = CameraState {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            distance: 5.2,
            target: [0.0, 0.0, 0.0],
            projection: ProjectionMode::Perspective,
            focal_length_mm: 85,
            locked: false,
            flip_h: false,
            slots,
        };
        self.state.camera = def;
        self.dirty = true;
    }

    pub fn apply_canvas_sample_hex(
        &mut self,
        key_hex: [u8; 3],
        mid_hex: [u8; 3],
        shadow_hex: [u8; 3],
        estimated_kelvin: u32,
        auto_apply: bool,
    ) {
        self.state.canvas_sample.active = true;
        self.state.canvas_sample.auto_apply = auto_apply;
        self.state.canvas_sample.key_hex = srgb_u8_to_hex(key_hex);
        self.state.canvas_sample.mid_hex = srgb_u8_to_hex(mid_hex);
        self.state.canvas_sample.shadow_hex = srgb_u8_to_hex(shadow_hex);
        self.state.canvas_sample.estimated_kelvin = estimated_kelvin.clamp(1800, 12000);
        self.dirty = true;
    }

    /// Sets light `light_idx` Kelvin (`1800..=12000`) and updates complementary bounce when
    /// `warm_key_cool_bounce_lock` is active. Automatically coalesces inside `begin_gesture`/`commit_gesture`.
    pub fn set_light_kelvin(&mut self, light_idx: usize, kelvin: u32) -> bool {
        if light_idx >= self.state.lighting.lights.len() {
            return false;
        }
        self.push_undo_checkpoint();
        let clamped = kelvin.clamp(1800, 12000);
        if let Some(light) = self.state.lighting.lights.get_mut(light_idx) {
            light.kelvin = clamped;
            light.color_mode = LightColorMode::Kelvin;
            light.tint_rgb = [1.0, 1.0, 1.0];
        }
        if light_idx == 0 {
            self.state.sync_warm_key_cool_bounce();
        }
        self.dirty = true;
        true
    }

    /// Enables/disables `Warm Key <-> Cool Bounce` lock and immediately syncs bounce when enabled.
    pub fn set_warm_key_cool_bounce_lock(&mut self, enabled: bool) {
        if self.state.lighting.warm_key_cool_bounce_lock == enabled {
            return;
        }
        self.push_undo_checkpoint();
        self.state.lighting.warm_key_cool_bounce_lock = enabled;
        self.state.sync_warm_key_cool_bounce();
        self.dirty = true;
    }

    pub fn set_slot_asset(
        &mut self,
        slot_idx: usize,
        asset_id: &str,
        label: Option<&str>,
    ) -> Result<(), StateError> {
        if slot_idx >= MAX_SCENE_SLOTS {
            return Err(StateError::Validation(format!(
                "slot_idx out of bounds: {slot_idx}"
            )));
        }
        if !is_valid_logical_asset_id(asset_id) {
            return Err(StateError::Validation(format!(
                "invalid asset_id '{asset_id}'"
            )));
        }
        self.push_undo_checkpoint();
        let slots = self.state.ensure_scene_slots();
        slots[slot_idx].slot_index = slot_idx as u8;
        slots[slot_idx].enabled = true;
        slots[slot_idx].asset_id = asset_id.to_string();
        slots[slot_idx].label = label.unwrap_or(asset_id).to_string();
        if slot_idx == 0 {
            slots[0].attach_socket = HandSocketKind::None;
            slots[0].socket_host_slot = None;
        }
        self.state.sync_slot0_to_legacy_asset();
        self.dirty = true;
        Ok(())
    }

    pub fn clear_slot(&mut self, slot_idx: usize) -> Result<(), StateError> {
        if slot_idx >= MAX_SCENE_SLOTS {
            return Err(StateError::Validation(format!(
                "slot_idx out of bounds: {slot_idx}"
            )));
        }
        self.push_undo_checkpoint();
        let slots = self.state.ensure_scene_slots();
        slots[slot_idx] = SceneSlotState {
            slot_index: slot_idx as u8,
            ..SceneSlotState::default()
        };
        for s in slots.iter_mut() {
            if s.socket_host_slot == Some(slot_idx as u8) {
                s.attach_socket = HandSocketKind::None;
                s.socket_host_slot = None;
            }
        }
        self.state.sync_slot0_to_legacy_asset();
        self.dirty = true;
        Ok(())
    }

    pub fn set_slot_transform(
        &mut self,
        slot_idx: usize,
        position: [f32; 3],
        rotation_deg: [f32; 3],
        scale: f32,
    ) -> Result<(), StateError> {
        if slot_idx >= MAX_SCENE_SLOTS {
            return Err(StateError::Validation(format!(
                "slot_idx out of bounds: {slot_idx}"
            )));
        }
        if !scale.is_finite()
            || position.iter().any(|v| !v.is_finite())
            || rotation_deg.iter().any(|v| !v.is_finite())
        {
            return Err(StateError::Validation(
                "slot transform values must be finite".into(),
            ));
        }
        self.push_undo_checkpoint();
        let slots = self.state.ensure_scene_slots();
        slots[slot_idx].position = [
            position[0].clamp(-20.0, 20.0),
            position[1].clamp(-20.0, 20.0),
            position[2].clamp(-20.0, 20.0),
        ];
        slots[slot_idx].rotation_deg = [
            rotation_deg[0].clamp(-360.0, 360.0),
            rotation_deg[1].clamp(-360.0, 360.0),
            rotation_deg[2].clamp(-360.0, 360.0),
        ];
        slots[slot_idx].scale = scale.clamp(0.1, 4.0);
        self.dirty = true;
        Ok(())
    }

    pub fn set_slot_socket(
        &mut self,
        slot_idx: usize,
        socket: HandSocketKind,
        host_slot: Option<u8>,
    ) -> Result<(), StateError> {
        if slot_idx >= MAX_SCENE_SLOTS {
            return Err(StateError::Validation(format!(
                "slot_idx out of bounds: {slot_idx}"
            )));
        }
        if let Some(h) = host_slot {
            if h as usize >= MAX_SCENE_SLOTS || h as usize == slot_idx {
                return Err(StateError::Validation(format!(
                    "invalid socket_host_slot {h} for slot {slot_idx}"
                )));
            }
        }
        self.push_undo_checkpoint();
        let slots = self.state.ensure_scene_slots();
        slots[slot_idx].attach_socket = socket;
        slots[slot_idx].socket_host_slot = if socket == HandSocketKind::None {
            None
        } else {
            host_slot
        };
        self.dirty = true;
        Ok(())
    }

    pub fn set_active_slot(&mut self, slot_idx: usize) -> Result<(), StateError> {
        if slot_idx >= MAX_SCENE_SLOTS {
            return Err(StateError::Validation(format!(
                "slot_idx out of bounds: {slot_idx}"
            )));
        }
        self.state.active_slot = slot_idx as u8;
        self.dirty = true;
        Ok(())
    }

    pub fn set_transform_mode(&mut self, mode: TransformToolMode) {
        if self.state.transform_mode != mode {
            self.state.transform_mode = mode;
            self.dirty = true;
        }
    }

    pub fn build_camera_uniforms(&self, width: u32, height: u32, dpr: f32) -> CameraUniforms {
        Self::build_camera_uniforms_from(&self.state, width, height, dpr)
    }

    pub fn build_camera_uniforms_from(
        state: &HeliodonState,
        width: u32,
        height: u32,
        dpr: f32,
    ) -> CameraUniforms {
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let aspect = w / h;
        let cam = &state.camera;

        let target = Vec3::from_array(cam.target);
        let dir = spherical_to_dir(cam.yaw_deg, cam.pitch_deg);
        let eye = target + dir * cam.distance;
        let up = Vec3::Y;

        let view = look_at_mat4(eye, target, up);
        let near = 0.05_f32;
        let far = 50.0_f32;
        let focal_mm = cam.focal_length_mm as f32;
        let fov_rad = 2.0 * (12.0 / focal_mm).atan();

        let (proj, is_ortho) = match cam.projection {
            ProjectionMode::Perspective => (directx::perspective(fov_rad, aspect, near, far), 0.0),
            ProjectionMode::Ortho => {
                let half_h = (cam.distance * (0.5 * fov_rad).tan()).max(0.25);
                let half_w = half_h * aspect;
                (
                    directx::orthographic(-half_w, half_w, -half_h, half_h, near, far),
                    1.0,
                )
            }
        };

        let view_proj = proj * view;
        let inv_view_proj = view_proj.inverse();
        let tt = &state.asset.turntable_deg;

        CameraUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: inv_view_proj.to_cols_array_2d(),
            view: view.to_cols_array_2d(),
            camera_pos_fov: [eye.x, eye.y, eye.z, fov_rad],
            viewport_params: [w, h, 1.0 / w, 1.0 / h],
            clip_and_proj: [near, far, is_ortho, focal_mm],
            model_turntable: [
                tt.yaw.to_radians(),
                tt.pitch.to_radians(),
                tt.roll.to_radians(),
                dpr.max(0.5),
            ],
        }
    }

    pub fn build_light_rig_uniforms(&self, tier_config: &TierConfig) -> LightRigUniforms {
        Self::build_light_rig_uniforms_from(&self.state, tier_config)
    }

    pub fn build_light_rig_uniforms_from(
        state: &HeliodonState,
        tier_config: &TierConfig,
    ) -> LightRigUniforms {
        Self::build_light_rig_uniforms_with_bounds(state, tier_config, None)
    }

    pub fn build_light_rig_uniforms_with_bounds(
        state: &HeliodonState,
        tier_config: &TierConfig,
        scene_bounds: Option<(Vec3, f32)>,
    ) -> LightRigUniforms {
        let lighting = &state.lighting;
        let mut lights_gpu = [LightGpu::default(); MAX_LIGHTS];
        let mut solo_idx = u32::MAX;

        for (i, l) in lighting.lights.iter().take(MAX_LIGHTS).enumerate() {
            if l.solo && solo_idx == u32::MAX {
                solo_idx = i as u32;
            }
            let dir_or_pos = match l.kind {
                LightKind::Point => spherical_to_dir(l.azimuth_deg, l.elevation_deg) * l.distance,
                LightKind::Area => spherical_to_dir(l.azimuth_deg, l.elevation_deg) * l.distance,
                _ => spherical_to_dir(l.azimuth_deg, l.elevation_deg),
            };
            let rgb = l.resolved_linear_rgb();
            let right_axis = if dir_or_pos.length_squared() > 1e-6 {
                let n = -dir_or_pos.normalize();
                let up_ref = if n.y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
                n.cross(up_ref).normalize_or_zero()
            } else {
                Vec3::X
            };

            let mut flags = 0_u32;
            if l.enabled {
                flags |= LIGHT_FLAG_ENABLED;
            }
            if l.muted {
                flags |= LIGHT_FLAG_MUTED;
            }
            if l.solo {
                flags |= LIGHT_FLAG_SOLO;
            }
            if l.casts_shadow {
                flags |= LIGHT_FLAG_CASTS_SHADOW;
            }

            let w_meta = match l.kind {
                LightKind::Area => l.area_size[0],
                LightKind::Point => 0.15,
                _ => 0.0,
            };

            lights_gpu[i] = LightGpu {
                position_or_dir: [dir_or_pos.x, dir_or_pos.y, dir_or_pos.z, w_meta],
                color_intensity: [rgb[0], rgb[1], rgb[2], l.intensity],
                area_tangent_height: [right_axis.x, right_axis.y, right_axis.z, l.area_size[1]],
                flags_and_meta: [l.kind.gpu_code(), flags, l.kelvin, 0],
            };
        }

        // Key light shadow matrix: exact legacy tight-fit for centered unit sphere, or enclosing
        // bounding-sphere frustum across all active 4-slot subjects.
        let key_dir = lighting
            .lights
            .first()
            .map(|k| spherical_to_dir(k.azimuth_deg, k.elevation_deg))
            .unwrap_or_else(|| spherical_to_dir(45.0, 42.0));
        let shadow_up = if key_dir.y.abs() > 0.98 { Vec3::Z } else { Vec3::Y };
        let (shadow_target, frustum_half, shadow_dist, shadow_near, shadow_far) =
            match scene_bounds {
                Some((center, radius))
                    if center.is_finite()
                        && radius.is_finite()
                        && (center.length() > 1e-3 || radius > 0.52) =>
                {
                    let eff_r = radius.clamp(0.5, 25.0);
                    let min_half = if state.asset.ground_plane_enabled {
                        1.50_f32
                    } else {
                        0.62_f32
                    };
                    let fh = (eff_r * 1.18).max(min_half);
                    let dist = (eff_r * 3.2).max(2.0);
                    let near = (dist - fh * 1.4).max(0.1);
                    let far = dist + fh * 1.4;
                    (center, fh, dist, near, far)
                }
                _ => {
                    if state.asset.ground_plane_enabled {
                        (Vec3::ZERO, 1.50_f32, 2.4_f32, 0.2_f32, 4.6_f32)
                    } else {
                        (Vec3::ZERO, 0.62_f32, 2.0_f32, 0.5_f32, 3.5_f32)
                    }
                }
            };
        let shadow_view = look_at_mat4(
            shadow_target + key_dir * shadow_dist,
            shadow_target,
            shadow_up,
        );
        let shadow_proj = directx::orthographic(
            -frustum_half,
            frustum_half,
            -frustum_half,
            frustum_half,
            shadow_near,
            shadow_far,
        );
        let key_light_view_proj = (shadow_proj * shadow_view).to_cols_array_2d();

        let (key_tint, shadow_tint) =
            if state.canvas_sample.active && state.canvas_sample.auto_apply {
                let k = hex_to_linear_rgb(&state.canvas_sample.key_hex)
                    .unwrap_or([1.0, 1.0, 1.0]);
                let s = hex_to_linear_rgb(&state.canvas_sample.shadow_hex)
                    .unwrap_or([0.05, 0.05, 0.06]);
                ([k[0], k[1], k[2], 0.35], [s[0], s[1], s[2], 0.25])
            } else {
                ([1.0, 1.0, 1.0, 0.0], [0.0, 0.0, 0.0, 0.0])
            };

        let exposure_linear = 2.0_f32.powf(lighting.exposure_ev);
        let hemi = &lighting.hemisphere;
        let sky_rgb = hex_to_linear_rgb(&hemi.sky_hex).unwrap_or([0.52, 0.68, 1.0]);
        let ground_rgb = hex_to_linear_rgb(&hemi.ground_hex).unwrap_or([0.07, 0.05, 0.036]);
        let blocker = &lighting.shadow_blocker;
        let key_soft = lighting.lights.first().map(|l| l.area_size[0]).unwrap_or(0.5);
        let pcf_radius = (1.15 + key_soft * 1.15).clamp(1.15, 4.6);
        let texel_scale =
            (frustum_half / 0.62) * (2048.0 / tier_config.shadow_map_size.max(1) as f32).sqrt();
        let normal_offset_bias = 0.0038 * texel_scale;

        // Scene-independent orthographic Gobo projection centered on the primary subject origin.
        // Intentionally decoupled from `key_light_view_proj` / `ground_plane_enabled` / multi-slot bbox.
        const GOBO_HALF_EXTENT: f32 = 0.40;
        let gobo_up = if key_dir.y.abs() > 0.98 { Vec3::Z } else { Vec3::Y };
        let gobo_view = look_at_mat4(key_dir * 2.0, Vec3::ZERO, gobo_up);
        let gobo_ortho = directx::orthographic(
            -GOBO_HALF_EXTENT,
            GOBO_HALF_EXTENT,
            -GOBO_HALF_EXTENT,
            GOBO_HALF_EXTENT,
            0.1,
            10.0,
        );
        let gobo_proj = (gobo_ortho * gobo_view).to_cols_array_2d();
        let gobo_params = [
            lighting.gobo_mode.gpu_code() as f32,
            lighting.gobo_scale.clamp(0.25, 4.0),
            lighting.gobo_rotation_deg.to_radians(),
            lighting.gobo_softness.clamp(0.0, 1.0) * 5.5,
        ];

        LightRigUniforms {
            key_light_view_proj,
            lights: lights_gpu,
            hdri_params: [
                lighting.hdri.rotation_deg.to_radians(),
                lighting.hdri.intensity,
                0.0,
                exposure_linear,
            ],
            shadow_params: [
                tier_config.shadow_map_size as f32,
                normal_offset_bias,
                pcf_radius,
                1.0,
            ],
            rig_counts: [
                lighting.lights.len().min(MAX_LIGHTS) as u32,
                solo_idx,
                lighting.hdri.source.index(),
                tier_config.tier as u32,
            ],
            canvas_key_tint: key_tint,
            canvas_shadow_tint: shadow_tint,
            hemi_sky_intensity: [sky_rgb[0], sky_rgb[1], sky_rgb[2], hemi.intensity],
            hemi_ground_enabled: [
                ground_rgb[0],
                ground_rgb[1],
                ground_rgb[2],
                if hemi.enabled { 1.0 } else { 0.0 },
            ],
            blocker_params: [
                if blocker.enabled { 1.0 } else { 0.0 },
                blocker.azimuth_deg.to_radians(),
                blocker.elevation_deg.to_radians(),
                blocker.size,
            ],
            gobo_proj,
            gobo_params,
        }
    }

    pub fn build_material_uniforms(&self) -> MaterialUniforms {
        Self::build_material_uniforms_from(&self.state)
    }

    pub fn build_material_uniforms_from(state: &HeliodonState) -> MaterialUniforms {
        let m = &state.material;
        let albedo = hex_to_linear_rgb(&m.albedo_srgb).unwrap_or([0.55, 0.49, 0.42]);
        let sss_scatter = hex_to_linear_rgb(&m.sss_scatter_hex).unwrap_or([0.88, 0.24, 0.14]);
        let sss_weight = match m.preset {
            MaterialPreset::SkinSss => m.sss_weight.max(0.65),
            _ => m.sss_weight,
        };
        let metallic = match m.preset {
            MaterialPreset::Metallic => m.metallic.max(0.85),
            _ => m.metallic,
        };
        let fresnel_weight = match m.preset {
            MaterialPreset::Fresnel => m.fresnel_rim_weight.max(0.75),
            _ => m.fresnel_rim_weight,
        };
        let mat_flags = if m.planar_shading {
            MATERIAL_FLAG_PLANAR_SHADING
        } else {
            0
        };
        let params0 = match m.preset {
            MaterialPreset::Toon => [
                m.toon_steps.clamp(2, 6) as f32,
                m.toon_hardness.clamp(0.0, 1.0),
                0.0,
                0.0,
            ],
            MaterialPreset::Hair => [m.hair_anisotropy.clamp(0.0, 1.0), 0.10, -0.18, 0.0],
            MaterialPreset::Cloth => [m.cloth_sheen.clamp(0.0, 1.0), 0.45, 0.0, 0.0],
            MaterialPreset::Ceramic => [m.ceramic_clearcoat.clamp(0.0, 1.0), 0.06, 0.0, 0.0],
            MaterialPreset::MatCap => [m.matcap_preset_id.min(4) as f32, 1.0, 0.0, 0.0],
            _ => [0.0; 4],
        };

        MaterialUniforms {
            base_color_roughness: [albedo[0], albedo[1], albedo[2], m.roughness.clamp(0.04, 1.0)],
            surface_params: [metallic, sss_weight, 1.4, fresnel_weight],
            sss_scatter_color: [sss_scatter[0], sss_scatter[1], sss_scatter[2], 3.2],
            material_flags: [m.preset.gpu_code(), 0, 0, mat_flags],
            params0,
            params1: [0.0; 4],
        }
    }

    pub fn build_post_process_uniforms(
        &self,
        width: u32,
        height: u32,
        transparent_bg: bool,
        output_needs_srgb_encode: bool,
    ) -> PostProcessUniforms {
        Self::build_post_process_uniforms_from(
            &self.state,
            width,
            height,
            transparent_bg,
            output_needs_srgb_encode,
        )
    }

    pub fn build_post_process_uniforms_from(
        state: &HeliodonState,
        width: u32,
        height: u32,
        transparent_bg: bool,
        output_needs_srgb_encode: bool,
    ) -> PostProcessUniforms {
        let effective_ref_mode = if transparent_bg {
            RefViewMode::Off
        } else {
            state.reference.view_mode
        };
        let vp_3d = viewport_3d_rect(width, height, effective_ref_mode, state.reference.split_pos);
        let actual_split = vp_3d.x as f32 / width.max(1) as f32;
        Self::build_post_process_uniforms_with_ref(
            state,
            width,
            height,
            transparent_bg,
            output_needs_srgb_encode,
            false,
            1.0,
            effective_ref_mode,
            actual_split,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_post_process_uniforms_with_ref(
        state: &HeliodonState,
        width: u32,
        height: u32,
        transparent_bg: bool,
        output_needs_srgb_encode: bool,
        has_ref_tex: bool,
        ref_tex_aspect: f32,
        effective_ref_mode: RefViewMode,
        actual_split_pos: f32,
    ) -> PostProcessUniforms {
        const CALIBRATED_GRAY_LINEAR: [f32; 3] = [0.215_860_5, 0.215_860_5, 0.215_860_5];
        const DARK_STUDIO_LINEAR: [f32; 3] = [0.012_286_487, 0.013_702_083, 0.017_641_955];

        let ui = &state.ui;
        let vs = &state.value_study;
        let rp = &state.reference;

        let use_calibrated_gray =
            ui.calibrated_gray_backdrop || matches!(ui.theme, Theme::EditorialLight);
        let backdrop_rgb = if use_calibrated_gray {
            CALIBRATED_GRAY_LINEAR
        } else {
            DARK_STUDIO_LINEAR
        };

        let term_rgb = hex_to_linear_rgb(&vs.terminator_color_hex)
            .unwrap_or([0.07819, 0.20508, 0.93869]);

        let mut overlay_flags = 0_u32;
        if vs.terminator_enabled {
            overlay_flags |= POST_OVERLAY_TERMINATOR;
        }
        if ui.calibrated_gray_frame {
            overlay_flags |= POST_OVERLAY_CALIBRATED_GRAY_FRAME;
        }
        if use_calibrated_gray {
            overlay_flags |= POST_OVERLAY_CALIBRATED_GRAY_BG;
        }
        if state.camera.flip_h {
            overlay_flags |= POST_OVERLAY_FLIP_H;
        }
        if vs.form_vs_cast_shadow_mode {
            overlay_flags |= POST_OVERLAY_FORM_VS_CAST_SHADOW;
        }

        let mut ref_flags = 0_u32;
        if rp.filter_enabled {
            ref_flags |= REF_FLAG_FILTER_TOO;
        }
        if has_ref_tex {
            ref_flags |= REF_FLAG_HAS_TEX;
        }
        if state.camera.flip_h {
            ref_flags |= REF_FLAG_FLIP_H;
        }

        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let squint = if vs.squint_enabled { vs.squint_amount } else { 0.0 };
        let clean_aspect = if ref_tex_aspect.is_finite() && ref_tex_aspect > 1e-4 {
            ref_tex_aspect
        } else {
            1.0
        };

        PostProcessUniforms {
            backdrop_color_alpha: [
                backdrop_rgb[0],
                backdrop_rgb[1],
                backdrop_rgb[2],
                if transparent_bg { 1.0 } else { 0.0 },
            ],
            value_notan_params: [vs.notan_threshold_bias, 1.5, 0.88, squint],
            terminator_color_squint: [term_rgb[0], term_rgb[1], term_rgb[2], 1.15],
            modes_packed: [
                vs.tonemap.gpu_code(),
                vs.value_mode.gpu_code(),
                overlay_flags,
                if output_needs_srgb_encode { 1 } else { 0 },
            ],
            resolution_info: [w, h, 1.0 / w, 1.0 / h],
            ref_params0: [
                rp.opacity.clamp(0.0, 1.0),
                actual_split_pos.clamp(0.20, 0.80),
                rp.zoom.clamp(0.25, 4.0),
                clean_aspect,
            ],
            ref_params1: [
                rp.pan_xy[0].clamp(-2.0, 2.0),
                rp.pan_xy[1].clamp(-2.0, 2.0),
                w / h,
                0.0,
            ],
            ref_modes: [effective_ref_mode.gpu_code(), ref_flags, 0, 0],
        }
    }

    pub fn build_skinning_uniforms(&self) -> SkinningUniforms {
        Self::build_skinning_uniforms_from(&self.state)
    }

    pub fn build_skinning_uniforms_from(state: &HeliodonState) -> SkinningUniforms {
        let mut out = SkinningUniforms::default();
        let tt = &state.asset.turntable_deg;
        let rot = glam::Quat::from_euler(
            EulerRot::YXZ,
            tt.yaw.to_radians(),
            tt.pitch.to_radians(),
            tt.roll.to_radians(),
        )
        .normalize();
        out.joint_dual_quats[0] =
            DualQuat::from_rotation_translation(rot.to_array(), [0.0, 0.0, 0.0]);
        out.skin_meta = [1, RIG_TIER_STATIC_TURNTABLE, 0, 0];
        out
    }

    /// Unused helper kept clean for unit-sphere turntable validation.
    pub fn identity_mat4() -> [[f32; 4]; 4] {
        IDENTITY_MAT4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_json_round_trip_and_strict_validation() {
        let state = HeliodonState::default();
        let json = state.to_json_string().unwrap();
        let parsed = HeliodonState::from_json_str(&json).unwrap();
        assert_eq!(state, parsed);

        // Forward-compatible: unknown fields from newer versions are ignored cleanly.
        let forward_compat_json =
            json.replace("\"schema_version\": 1", "\"schema_version\": 1, \"rogue\": 42");
        assert!(HeliodonState::from_json_str(&forward_compat_json).is_ok());

        // Camera lock blocks orbit/zoom/pan, and gesture undo coalesces drags to 1 snapshot.
        let mut ctrl = StateController::new(state.clone());
        ctrl.begin_gesture();
        ctrl.orbit_camera(0.2, 0.1);
        ctrl.orbit_camera(0.2, 0.1);
        ctrl.commit_gesture();
        assert!(ctrl.can_undo());
        assert!(ctrl.undo());
        assert!((ctrl.state().camera.yaw_deg - 0.0).abs() < 1e-4);
        assert!(ctrl.redo());
        assert!(ctrl.state().camera.yaw_deg > 10.0);

        ctrl.state_mut().camera.locked = true;
        let locked_yaw = ctrl.state().camera.yaw_deg;
        ctrl.orbit_camera(0.5, 0.2);
        assert!((ctrl.state().camera.yaw_deg - locked_yaw).abs() < 1e-4);

        assert!(ctrl.save_camera_slot(0));
        ctrl.state_mut().camera.locked = false;
        ctrl.orbit_camera(0.3, 0.0);
        assert!(ctrl.recall_camera_slot(0));
        assert!((ctrl.state().camera.yaw_deg - locked_yaw).abs() < 1e-4);

        // Invalid focal length must fail validation.
        let mut bad_focal = state.clone();
        bad_focal.camera.focal_length_mm = 70;
        assert!(bad_focal.validate().is_err());

        // 5th light must fail validation.
        let mut too_many_lights = state;
        let l = too_many_lights.lighting.lights[0].clone();
        too_many_lights.lighting.lights.extend([l.clone(), l.clone(), l.clone(), l]);
        assert!(too_many_lights.validate().is_err());
    }

    #[test]
    fn all_five_classic_presets_apply_cleanly() {
        let mut state = HeliodonState::default();
        for id in [
            "classic_rembrandt",
            "classic_loop",
            "classic_split",
            "classic_butterfly",
            "classic_rim_drama",
        ] {
            state.apply_classic_preset(id).unwrap();
            state.validate().unwrap();
            assert_eq!(state.lighting.active_preset_id.as_deref(), Some(id));
        }
        assert!(state.apply_classic_preset("classic_nonexistent").is_err());
    }

    #[test]
    fn value_mode_notan_serde_roundtrip() {
        for (mode, expected) in [
            (ValueMode::Off, "\"off\""),
            (ValueMode::Rec709, "\"rec709\""),
            (ValueMode::Oklab, "\"oklab\""),
            (ValueMode::Notan2t, "\"notan_2t\""),
            (ValueMode::Notan3t, "\"notan_3t\""),
            (ValueMode::Notan5t, "\"notan_5t\""),
            (ValueMode::Silhouette, "\"silhouette\""),
        ] {
            let s = serde_json::to_string(&mode).unwrap();
            assert_eq!(s, expected);
            let mut st = HeliodonState::default();
            st.value_study.value_mode = mode;
            let parsed = HeliodonState::from_json_str(&st.to_json_string().unwrap()).unwrap();
            assert_eq!(parsed.value_study.value_mode, mode);
        }
        let legacy: ValueMode = serde_json::from_str("\"notan3t\"").unwrap();
        assert_eq!(legacy, ValueMode::Notan3t);
    }
}
