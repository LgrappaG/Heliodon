//! Unified articulated hand rig state, deterministic FK solver, and 2D viewport capsule projection.

use serde::{Deserialize, Serialize};

use crate::state::{
    viewport_3d_rect, HandSocketKind, HeliodonState, StateController, StateError, TurntableDeg,
};
use crate::uniforms::{
    DualQuat, SkinningUniforms, IDENTITY_DUAL_QUAT, MAX_JOINTS, RIG_TIER_SKINNED_64,
    SKIN_FLAG_MIRROR_X,
};
use glam::{Mat3, Mat4, Quat, Vec3, Vec4};

fn default_true() -> bool {
    true
}

/// Typed joint identifiers for a 22-bone articulated hand armature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandJointId {
    Forearm,
    Wrist,
    PalmThumb,
    PalmIndex,
    PalmMiddle,
    PalmRing,
    PalmPinky,
    Thumb01,
    Thumb02,
    Thumb03,
    Index01,
    Index02,
    Index03,
    Middle01,
    Middle02,
    Middle03,
    Ring01,
    Ring02,
    Ring03,
    Pinky01,
    Pinky02,
    Pinky03,
}

impl HandJointId {
    pub fn finger(self) -> Option<HandFinger> {
        match self {
            Self::PalmThumb | Self::Thumb01 | Self::Thumb02 | Self::Thumb03 => {
                Some(HandFinger::Thumb)
            }
            Self::PalmIndex | Self::Index01 | Self::Index02 | Self::Index03 => {
                Some(HandFinger::Index)
            }
            Self::PalmMiddle | Self::Middle01 | Self::Middle02 | Self::Middle03 => {
                Some(HandFinger::Middle)
            }
            Self::PalmRing | Self::Ring01 | Self::Ring02 | Self::Ring03 => Some(HandFinger::Ring),
            Self::PalmPinky | Self::Pinky01 | Self::Pinky02 | Self::Pinky03 => {
                Some(HandFinger::Pinky)
            }
            Self::Forearm | Self::Wrist => None,
        }
    }
}

/// Five fingers in anatomical order (`Thumb = 0` .. `Pinky = 4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum HandFinger {
    Thumb = 0,
    Index = 1,
    Middle = 2,
    Ring = 3,
    Pinky = 4,
}

impl HandFinger {
    pub const ALL: [Self; 5] = [
        Self::Thumb,
        Self::Index,
        Self::Middle,
        Self::Ring,
        Self::Pinky,
    ];

    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Thumb),
            1 => Some(Self::Index),
            2 => Some(Self::Middle),
            3 => Some(Self::Ring),
            4 => Some(Self::Pinky),
            _ => None,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// 8 compact built-in hand pose presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandPresetId {
    Relaxed,
    Open,
    Fist,
    Point,
    Pinch,
    Peace,
    Grasp,
    Cup,
}

impl HandPresetId {
    pub fn from_str_id(id: &str) -> Option<Self> {
        match id {
            "relaxed" => Some(Self::Relaxed),
            "open" => Some(Self::Open),
            "fist" => Some(Self::Fist),
            "point" => Some(Self::Point),
            "pinch" => Some(Self::Pinch),
            "peace" => Some(Self::Peace),
            "grasp" => Some(Self::Grasp),
            "cup" => Some(Self::Cup),
            _ => None,
        }
    }
}

/// Per-finger advanced pose overrides layered on top of Simple macros.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct FingerPoseOverride {
    #[serde(default)]
    pub curl: f32,
    #[serde(default)]
    pub splay: f32,
    #[serde(default)]
    pub twist: f32,
    #[serde(default)]
    pub mcp_deg: f32,
    #[serde(default)]
    pub pip_deg: f32,
    #[serde(default)]
    pub dip_deg: f32,
    #[serde(default)]
    pub pinned: bool,
}

impl FingerPoseOverride {
    pub fn validate(&self, idx: usize) -> Result<(), StateError> {
        for (name, val, min, max) in [
            ("curl", self.curl, -2.5, 2.5),
            ("splay", self.splay, -180.0, 180.0),
            ("twist", self.twist, -180.0, 180.0),
            ("mcp_deg", self.mcp_deg, -180.0, 180.0),
            ("pip_deg", self.pip_deg, -180.0, 180.0),
            ("dip_deg", self.dip_deg, -180.0, 180.0),
        ] {
            if !val.is_finite() || val < min || val > max {
                return Err(StateError::Validation(format!(
                    "hand_pose.fingers[{idx}].{name} must be within [{min}, {max}], got {val}"
                )));
            }
        }
        Ok(())
    }
}

/// Unified Simple + Advanced hand pose state (`#[serde(default)]` for full preset backward compat).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandPoseState {
    #[serde(default)]
    pub curl: f32,
    #[serde(default)]
    pub spread: f32,
    #[serde(default)]
    pub thumb_opposition: f32,
    #[serde(default)]
    pub palm_cup: f32,
    #[serde(default)]
    pub wrist_tilt: f32,
    #[serde(default)]
    pub wrist_turn: f32,
    #[serde(default)]
    pub wrist_roll: f32,
    #[serde(default)]
    pub mirror_left: bool,
    #[serde(default)]
    pub fingers: [FingerPoseOverride; 5],
    #[serde(default = "default_true")]
    pub anatomical_limits: bool,
}

impl Default for HandPoseState {
    fn default() -> Self {
        Self {
            curl: 0.0,
            spread: 0.0,
            thumb_opposition: 0.0,
            palm_cup: 0.0,
            wrist_tilt: 0.0,
            wrist_turn: 0.0,
            wrist_roll: 0.0,
            mirror_left: false,
            fingers: [FingerPoseOverride::default(); 5],
            anatomical_limits: true,
        }
    }
}

impl HandPoseState {
    pub fn validate(&self) -> Result<(), StateError> {
        for (name, val, min, max) in [
            ("curl", self.curl, -2.0, 2.0),
            ("spread", self.spread, -3.0, 3.0),
            ("thumb_opposition", self.thumb_opposition, -2.0, 2.0),
            ("palm_cup", self.palm_cup, -2.0, 2.0),
            ("wrist_tilt", self.wrist_tilt, -180.0, 180.0),
            ("wrist_turn", self.wrist_turn, -180.0, 180.0),
            ("wrist_roll", self.wrist_roll, -180.0, 180.0),
        ] {
            if !val.is_finite() || val < min || val > max {
                return Err(StateError::Validation(format!(
                    "hand_pose.{name} must be within [{min}, {max}], got {val}"
                )));
            }
        }
        for (i, f) in self.fingers.iter().enumerate() {
            f.validate(i)?;
        }
        Ok(())
    }

    /// Resets pose angles to neutral while preserving `mirror_left` and `anatomical_limits`.
    pub fn reset_keeping_handedness(&mut self) {
        let mirror = self.mirror_left;
        let limits = self.anatomical_limits;
        *self = Self::default();
        self.mirror_left = mirror;
        self.anatomical_limits = limits;
    }

    /// Applies one of the 8 built-in pose presets, preserving `mirror_left` and `anatomical_limits`.
    pub fn apply_preset(&mut self, preset_id: &str) -> Result<(), StateError> {
        let preset = HandPresetId::from_str_id(preset_id)
            .ok_or_else(|| StateError::UnknownPreset(preset_id.to_string()))?;
        let mirror = self.mirror_left;
        let limits = self.anatomical_limits;
        let mut next = Self {
            mirror_left: mirror,
            anatomical_limits: limits,
            ..Self::default()
        };

        match preset {
            HandPresetId::Relaxed => {
                next.curl = 0.14;
                next.spread = 0.06;
                next.thumb_opposition = 0.20;
                next.palm_cup = 0.12;
                next.wrist_tilt = -4.0;
            }
            HandPresetId::Open => {
                next.curl = 0.0;
                next.spread = 0.65;
                next.thumb_opposition = 0.0;
                next.palm_cup = 0.0;
                next.fingers[0].splay = 10.0;
                next.fingers[0].mcp_deg = -6.0;
                for fi in 1..5 {
                    next.fingers[fi].mcp_deg = -12.0;
                    next.fingers[fi].pip_deg = -12.0;
                    next.fingers[fi].dip_deg = -8.0;
                }
            }
            HandPresetId::Fist => {
                next.curl = 0.96;
                next.spread = -0.08;
                next.thumb_opposition = 0.50;
                next.palm_cup = 0.35;
                next.fingers[0].mcp_deg = 0.0;
                next.fingers[0].splay = -2.0;
                next.fingers[0].twist = -4.0;
                next.fingers[0].pip_deg = 24.0;
                next.fingers[0].dip_deg = 10.0;
            }
            HandPresetId::Point => {
                next.curl = 0.92;
                next.spread = -0.05;
                next.thumb_opposition = 0.48;
                next.palm_cup = 0.30;
                next.fingers[0].mcp_deg = 0.0;
                next.fingers[0].splay = -2.0;
                next.fingers[0].twist = -4.0;
                next.fingers[0].pip_deg = 24.0;
                next.fingers[0].dip_deg = 10.0;
                next.fingers[1].curl = -0.98;
                next.fingers[1].mcp_deg = -10.0;
                next.fingers[1].pip_deg = -10.0;
                next.fingers[1].dip_deg = -6.0;
                next.fingers[1].splay = 3.0;
            }
            HandPresetId::Pinch => {
                next.curl = 0.16;
                next.spread = 0.12;
                next.thumb_opposition = 0.80;
                next.palm_cup = 0.22;
                next.fingers[0].mcp_deg = 14.0;
                next.fingers[0].splay = 4.0;
                next.fingers[0].twist = 10.0;
                next.fingers[0].pip_deg = 14.0;
                next.fingers[0].dip_deg = 28.0;
                next.fingers[1].curl = 0.24;
                next.fingers[1].splay = -6.0;
                next.fingers[1].pip_deg = 10.0;
                next.fingers[1].dip_deg = 14.0;
            }
            HandPresetId::Peace => {
                next.curl = 0.92;
                next.spread = 0.0;
                next.thumb_opposition = 0.64;
                next.palm_cup = 0.32;
                next.fingers[0].mcp_deg = 6.0;
                next.fingers[0].splay = -4.0;
                next.fingers[0].twist = -4.0;
                next.fingers[0].pip_deg = 30.0;
                next.fingers[0].dip_deg = 12.0;
                next.fingers[1].curl = -0.98;
                next.fingers[1].mcp_deg = -10.0;
                next.fingers[1].pip_deg = -10.0;
                next.fingers[1].dip_deg = -6.0;
                next.fingers[1].splay = 11.0;
                next.fingers[2].curl = -0.98;
                next.fingers[2].mcp_deg = -10.0;
                next.fingers[2].pip_deg = -10.0;
                next.fingers[2].dip_deg = -6.0;
                next.fingers[2].splay = -9.0;
            }
            HandPresetId::Grasp => {
                next.curl = 0.52;
                next.spread = 0.14;
                next.thumb_opposition = 0.64;
                next.palm_cup = 0.40;
                next.wrist_tilt = 6.0;
                next.fingers[0].mcp_deg = 8.0;
                next.fingers[0].splay = 4.0;
                next.fingers[0].twist = 4.0;
                next.fingers[0].pip_deg = 8.0;
                next.fingers[0].dip_deg = 12.0;
            }
            HandPresetId::Cup => {
                next.curl = 0.34;
                next.spread = -0.24;
                next.thumb_opposition = 0.38;
                next.palm_cup = 0.92;
                next.wrist_tilt = 8.0;
                next.fingers[0].mcp_deg = 4.0;
                next.fingers[0].splay = 0.0;
                next.fingers[0].pip_deg = 4.0;
                next.fingers[0].dip_deg = 6.0;
            }
        }

        *self = next;
        Ok(())
    }

    /// Sets a single parameter by name (used by desktop IPC and direct viewport finger drag).
    pub fn set_param(
        &mut self,
        param: &str,
        value: f32,
        finger: Option<HandFinger>,
    ) -> Result<(), StateError> {
        if !value.is_finite() {
            return Err(StateError::Validation(format!(
                "hand_pose.{param} must be finite, got {value}"
            )));
        }
        let lim = self.anatomical_limits;
        match (param, finger) {
            ("curl", None) => {
                self.curl = if lim { value.clamp(0.0, 1.0) } else { value.clamp(-1.5, 2.0) };
            }
            ("spread", None) => {
                self.spread = if lim { value.clamp(-1.0, 1.0) } else { value.clamp(-2.5, 2.5) };
            }
            ("thumb_opposition", None) => {
                self.thumb_opposition = if lim { value.clamp(0.0, 1.0) } else { value.clamp(-1.5, 2.0) };
            }
            ("palm_cup", None) => {
                self.palm_cup = if lim { value.clamp(0.0, 1.0) } else { value.clamp(-1.5, 2.0) };
            }
            ("wrist_tilt", None) => {
                self.wrist_tilt = if lim { value.clamp(-75.0, 75.0) } else { value.clamp(-175.0, 175.0) };
            }
            ("wrist_turn", None) => {
                self.wrist_turn = if lim { value.clamp(-30.0, 30.0) } else { value.clamp(-175.0, 175.0) };
            }
            ("wrist_roll", None) => {
                self.wrist_roll = if lim { value.clamp(-90.0, 90.0) } else { value.clamp(-175.0, 175.0) };
            }
            ("mirror_left", None) => {
                self.mirror_left = value >= 0.5;
            }
            ("anatomical_limits", None) => {
                self.anatomical_limits = value >= 0.5;
            }
            ("curl", Some(f)) => {
                let ov = &mut self.fingers[f.index()];
                ov.curl = if lim { value.clamp(-1.0, 1.2) } else { value.clamp(-2.5, 2.5) };
            }
            ("splay", Some(f)) => {
                let ov = &mut self.fingers[f.index()];
                let max_splay = if f == HandFinger::Thumb { 25.0 } else { 20.0 };
                ov.splay = if lim {
                    value.clamp(-max_splay, max_splay)
                } else {
                    value.clamp(-175.0, 175.0)
                };
            }
            ("twist", Some(f)) => {
                let ov = &mut self.fingers[f.index()];
                ov.twist = if lim {
                    if f == HandFinger::Thumb {
                        value.clamp(-25.0, 30.0)
                    } else {
                        value.clamp(-12.0, 12.0)
                    }
                } else {
                    value.clamp(-175.0, 175.0)
                };
            }
            ("mcp_deg", Some(f)) => {
                let ov = &mut self.fingers[f.index()];
                ov.mcp_deg = if lim {
                    if f == HandFinger::Thumb {
                        value.clamp(-15.0, 38.0)
                    } else {
                        value.clamp(-40.0, 95.0)
                    }
                } else {
                    value.clamp(-175.0, 175.0)
                };
            }
            ("pip_deg", Some(f)) => {
                let ov = &mut self.fingers[f.index()];
                ov.pip_deg = if lim {
                    if f == HandFinger::Thumb {
                        value.clamp(-15.0, 55.0)
                    } else {
                        value.clamp(-20.0, 110.0)
                    }
                } else {
                    value.clamp(-175.0, 175.0)
                };
            }
            ("dip_deg", Some(f)) => {
                let ov = &mut self.fingers[f.index()];
                ov.dip_deg = if lim {
                    if f == HandFinger::Thumb {
                        value.clamp(-15.0, 70.0)
                    } else {
                        value.clamp(-20.0, 85.0)
                    }
                } else {
                    value.clamp(-175.0, 175.0)
                };
            }
            ("pinned", Some(f)) => {
                self.fingers[f.index()].pinned = value >= 0.5;
            }
            _ => {
                return Err(StateError::Validation(format!(
                    "unknown hand pose param '{param}' for finger {finger:?}"
                )));
            }
        }
        self.validate()
    }
}

/// One joint extracted from a glTF skin with bind pose TRS, inverse bind matrix, and anatomical axes.
#[derive(Debug, Clone)]
pub struct HandRigJoint {
    pub name: String,
    pub joint_id: Option<HandJointId>,
    pub parent: Option<usize>,
    pub rest_translation: [f32; 3],
    pub rest_rotation: [f32; 4],
    pub rest_scale: [f32; 3],
    pub inverse_bind_matrix: [[f32; 4]; 4],
    /// Local unit axis where positive rotation curls/flexes toward the palm (or across palm for thumb).
    pub local_flex_axis: [f32; 3],
    /// Local unit axis where positive rotation splays/abducts radially in the hand plane.
    pub local_splay_axis: [f32; 3],
    /// Local longitudinal unit axis for axial pronation/supination twist.
    pub local_twist_axis: [f32; 3],
}

/// Complete hand skeleton extracted from a rigged `.glb`/`.gltf` asset.
#[derive(Debug, Clone)]
pub struct HandRigSkeleton {
    pub joints: Vec<HandRigJoint>,
    /// Topological order of joint indices (parents guaranteed before children).
    pub topo_order: Vec<usize>,
    /// Ancestor node transform above skin root joints in glTF scene hierarchy.
    pub root_pre_transform: [[f32; 4]; 4],
    /// Normalization matrix mapping raw bind-space vertices to unit-sphere aligned space.
    pub norm_matrix: [[f32; 4]; 4],
    /// Inverse of `norm_matrix`.
    pub norm_inv_matrix: [[f32; 4]; 4],
    /// Any deform joint names from the skin that did not map to a `HandJointId`.
    pub unmapped_joints: Vec<String>,
}

/// Output of deterministic FK evaluation (`SkinningUniforms` + posed world joint positions).
#[derive(Debug, Clone)]
pub struct HandEvalOutput {
    pub skinning: SkinningUniforms,
    pub joint_world_positions: Vec<[f32; 3]>,
    pub finger_joint_indices: [[Option<usize>; 4]; 5],
    pub finger_tip_world_positions: [Option<[f32; 3]>; 5],
}

/// Screen-space finger chain projected for direct 1D viewport finger drag hit-testing.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectedFingerCapsule {
    pub finger: u8,
    pub points: Vec<[f32; 2]>,
    pub depth: f32,
}

/// Result of solving 3-joint anatomical thumb IK for a viewport cursor drag.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbIkSolveInfo {
    pub tip_screen: [f32; 2],
    pub target_screen: [f32; 2],
    pub tip_view_depth: f32,
    pub snapped_finger: Option<u8>,
    pub reach_error: f32,
}

fn clamp_opt(v: f32, min: f32, max: f32, limits: bool) -> f32 {
    if limits {
        v.clamp(min, max)
    } else {
        v.clamp(-175.0, 175.0)
    }
}

fn safe_unit_axis(raw: [f32; 3], fallback: Vec3) -> Vec3 {
    let v = Vec3::from_array(raw);
    if v.is_finite() && v.length_squared() > 1e-6 {
        v.normalize()
    } else {
        fallback
    }
}

/// Computes coupled anatomical CMC saddle angles `(lift_deg, sweep_deg, pronation_deg)`
/// split across `PalmThumb` (15% arc, 25% pronation) and `Thumb01` (85% arc, 75% pronation).
fn compute_thumb_cmc_angles(pose: &HandPoseState) -> (f32, f32, f32) {
    let ov = &pose.fingers[0];
    let lim = pose.anatomical_limits;
    let macro_lift = if ov.pinned {
        0.0
    } else {
        pose.thumb_opposition * 24.0 + pose.curl * 8.0 - pose.spread.max(0.0) * 5.0
    };
    let cmc_lift = clamp_opt(macro_lift + ov.mcp_deg, -15.0, 38.0, lim);

    let macro_sweep = if ov.pinned {
        0.0
    } else {
        pose.thumb_opposition * 11.0 + pose.curl * 5.0 - pose.spread * 16.0
    };
    let cmc_sweep = clamp_opt(macro_sweep + ov.curl * 10.0 - ov.splay, -25.0, 26.0, lim);

    let macro_pron = if ov.pinned {
        0.0
    } else {
        pose.thumb_opposition * 26.0 + pose.curl * 6.0
    };
    let coupled_lift_pron = ov.mcp_deg.max(0.0) * 0.20;
    let cmc_pron = clamp_opt(macro_pron + coupled_lift_pron + ov.twist, -20.0, 42.0, lim);

    (cmc_lift, cmc_sweep, cmc_pron)
}

fn compute_joint_delta_quat(joint: &HandRigJoint, pose: &HandPoseState) -> Quat {
    let Some(jid) = joint.joint_id else {
        return Quat::IDENTITY;
    };
    let lim = pose.anatomical_limits;
    let cascade = [0.75_f32, 0.94, 0.98, 1.02, 1.06];
    let flex_ax = safe_unit_axis(joint.local_flex_axis, Vec3::NEG_X);
    let splay_ax = safe_unit_axis(joint.local_splay_axis, Vec3::Z);
    let twist_ax = safe_unit_axis(joint.local_twist_axis, Vec3::Y);

    match jid {
        HandJointId::Forearm => Quat::IDENTITY,
        HandJointId::Wrist => {
            let tilt = clamp_opt(pose.wrist_tilt, -75.0, 75.0, lim);
            let turn = clamp_opt(pose.wrist_turn, -30.0, 30.0, lim);
            let roll = clamp_opt(pose.wrist_roll, -90.0, 90.0, lim);
            Quat::from_axis_angle(flex_ax, tilt.to_radians())
                * Quat::from_axis_angle(splay_ax, turn.to_radians())
                * Quat::from_axis_angle(twist_ax, roll.to_radians())
        }
        HandJointId::PalmThumb | HandJointId::Thumb01 => {
            let (split_arc, split_pron) = if jid == HandJointId::PalmThumb {
                (0.15_f32, 0.25_f32)
            } else {
                (0.85_f32, 0.75_f32)
            };
            let (cmc_lift, cmc_sweep, cmc_pron) = compute_thumb_cmc_angles(pose);
            Quat::from_axis_angle(flex_ax, (cmc_sweep * split_arc).to_radians())
                * Quat::from_axis_angle(splay_ax, (cmc_lift * split_arc).to_radians())
                * Quat::from_axis_angle(twist_ax, (-cmc_pron * split_pron).to_radians())
        }
        HandJointId::PalmIndex | HandJointId::PalmMiddle => Quat::IDENTITY,
        HandJointId::PalmRing => {
            let ov = &pose.fingers[3];
            if ov.pinned {
                return Quat::IDENTITY;
            }
            let cup_deg = clamp_opt(pose.palm_cup * 22.0, 0.0, 25.0, lim) * 0.50;
            Quat::from_axis_angle(flex_ax, cup_deg.to_radians())
                * Quat::from_axis_angle(twist_ax, (cup_deg * 0.25).to_radians())
        }
        HandJointId::PalmPinky => {
            let ov = &pose.fingers[4];
            if ov.pinned {
                return Quat::IDENTITY;
            }
            let cup_deg = clamp_opt(pose.palm_cup * 22.0, 0.0, 25.0, lim);
            Quat::from_axis_angle(flex_ax, cup_deg.to_radians())
                * Quat::from_axis_angle(twist_ax, (cup_deg * 0.25).to_radians())
        }
        HandJointId::Thumb02 => {
            let ov = &pose.fingers[0];
            let macro_curl = if ov.pinned { 0.0 } else { pose.curl };
            let mcp_deg = clamp_opt(macro_curl * 20.0 + ov.curl * 34.0 + ov.pip_deg, -15.0, 55.0, lim);
            Quat::from_axis_angle(flex_ax, mcp_deg.to_radians())
        }
        HandJointId::Thumb03 => {
            let ov = &pose.fingers[0];
            let macro_curl = if ov.pinned { 0.0 } else { pose.curl };
            let ip_deg = clamp_opt(macro_curl * 12.0 + ov.curl * 42.0 + ov.dip_deg, -15.0, 70.0, lim);
            Quat::from_axis_angle(flex_ax, ip_deg.to_radians())
        }
        HandJointId::Index01 | HandJointId::Middle01 | HandJointId::Ring01 | HandJointId::Pinky01 => {
            let fi = jid.finger().expect("finger joint").index();
            let ov = &pose.fingers[fi];
            let spread_weights = [0.0_f32, 16.0, 2.5, -9.0, -18.0];
            let splay_out_signs = [1.0_f32, 1.0, 1.0, -1.0, -1.0];
            let macro_curl = if ov.pinned { 0.0 } else { pose.curl * cascade[fi] };
            let macro_spread = if ov.pinned {
                0.0
            } else {
                pose.spread * spread_weights[fi]
            };
            let mcp_deg = clamp_opt(macro_curl * 68.0 + ov.curl * 68.0 + ov.mcp_deg, -20.0, 95.0, lim);
            let splay_deg = clamp_opt(
                macro_spread + ov.splay * splay_out_signs[fi],
                -20.0,
                20.0,
                lim,
            );
            let twist_deg = clamp_opt(ov.twist, -12.0, 12.0, lim);
            Quat::from_axis_angle(flex_ax, mcp_deg.to_radians())
                * Quat::from_axis_angle(splay_ax, splay_deg.to_radians())
                * Quat::from_axis_angle(twist_ax, twist_deg.to_radians())
        }
        HandJointId::Index02 | HandJointId::Middle02 | HandJointId::Ring02 | HandJointId::Pinky02 => {
            let fi = jid.finger().expect("finger joint").index();
            let ov = &pose.fingers[fi];
            let macro_curl = if ov.pinned { 0.0 } else { pose.curl * cascade[fi] };
            let pip_deg = clamp_opt(
                (macro_curl + ov.curl) * 84.0 + ov.pip_deg,
                -18.0,
                110.0,
                lim,
            );
            Quat::from_axis_angle(flex_ax, pip_deg.to_radians())
        }
        HandJointId::Index03 | HandJointId::Middle03 | HandJointId::Ring03 | HandJointId::Pinky03 => {
            let fi = jid.finger().expect("finger joint").index();
            let ov = &pose.fingers[fi];
            let macro_curl = if ov.pinned { 0.0 } else { pose.curl * cascade[fi] };
            let dip_deg = clamp_opt(
                (macro_curl + ov.curl) * 56.0 + ov.dip_deg,
                -12.0,
                85.0,
                lim,
            );
            Quat::from_axis_angle(flex_ax, dip_deg.to_radians())
        }
    }
}

/// Extracts a rigid `DualQuat` (`det = +1`) from a column-major affine transform `Mat4`.
/// Falls back to `IDENTITY_DUAL_QUAT` if non-finite, singular, or reflected (`det <= 0`).
pub fn dual_quat_from_rigid_mat4(m: Mat4) -> DualQuat {
    let cols = m.to_cols_array();
    if cols.iter().any(|v| !v.is_finite()) {
        return IDENTITY_DUAL_QUAT;
    }

    let c0 = m.x_axis.truncate();
    let c1 = m.y_axis.truncate();
    let c2 = m.z_axis.truncate();
    let t = m.w_axis.truncate();

    let l0_sq = c0.length_squared();
    if l0_sq <= 1e-12 {
        return IDENTITY_DUAL_QUAT;
    }
    let e0 = c0 / l0_sq.sqrt();
    let c1_orth = c1 - e0 * c1.dot(e0);
    let l1_sq = c1_orth.length_squared();
    if l1_sq <= 1e-12 {
        return IDENTITY_DUAL_QUAT;
    }
    let e1 = c1_orth / l1_sq.sqrt();
    let e2 = e0.cross(e1);
    if e2.dot(c2) <= 1e-6 {
        return IDENTITY_DUAL_QUAT;
    }

    let rot_q = Quat::from_mat3(&Mat3::from_cols(e0, e1, e2)).normalize();
    DualQuat::from_rotation_translation(rot_q.to_array(), t.to_array())
}

/// CPU reference implementation of WGSL `skin_dual_quat` for unit-test parity verification.
pub fn skin_vertex_dual_quat(
    dqs: &[DualQuat],
    joints: [u32; 4],
    weights: [f32; 4],
    pos: Vec3,
    normal: Vec3,
    mirror_x: bool,
) -> (Vec3, Vec3) {
    let load = |idx: u32| -> DualQuat {
        dqs.get((idx as usize).min(MAX_JOINTS - 1))
            .copied()
            .unwrap_or(IDENTITY_DUAL_QUAT)
    };
    let dq0 = load(joints[0]);
    let dq1 = load(joints[1]);
    let dq2 = load(joints[2]);
    let dq3 = load(joints[3]);

    let ref_real = if weights[0] > 0.0 {
        Vec4::from_array(dq0.real)
    } else if weights[1] > 0.0 {
        Vec4::from_array(dq1.real)
    } else if weights[2] > 0.0 {
        Vec4::from_array(dq2.real)
    } else if weights[3] > 0.0 {
        Vec4::from_array(dq3.real)
    } else {
        Vec4::from_array(dq0.real)
    };

    let inf = [
        (dq0, weights[0]),
        (dq1, weights[1]),
        (dq2, weights[2]),
        (dq3, weights[3]),
    ];
    let mut b_real = Vec4::ZERO;
    let mut b_dual = Vec4::ZERO;
    for (dq, w) in inf {
        let r = Vec4::from_array(dq.real);
        let d = Vec4::from_array(dq.dual);
        let s = if ref_real.dot(r) < 0.0 { -1.0 } else { 1.0 };
        b_real += r * (w * s);
        b_dual += d * (w * s);
    }

    let len_r = b_real.length();
    let (qr, qd) = if len_r > 1e-6 && b_real.is_finite() && b_dual.is_finite() {
        let inv_len = 1.0 / len_r;
        (b_real * inv_len, b_dual * inv_len)
    } else {
        (Vec4::new(0.0, 0.0, 0.0, 1.0), Vec4::ZERO)
    };

    let qr_xyz = qr.truncate();
    let qd_xyz = qd.truncate();
    let v_rot = pos + 2.0 * qr_xyz.cross(qr_xyz.cross(pos) + qr.w * pos);
    let t_vec = 2.0 * (qr.w * qd_xyz - qd.w * qr_xyz + qr_xyz.cross(qd_xyz));
    let mut skinned_pos = v_rot + t_vec;

    let n_rot = normal + 2.0 * qr_xyz.cross(qr_xyz.cross(normal) + qr.w * normal);
    let mut skinned_normal = if n_rot.length_squared() > 1e-12 {
        n_rot.normalize()
    } else {
        Vec3::Y
    };

    if mirror_x {
        skinned_pos.x = -skinned_pos.x;
        skinned_normal.x = -skinned_normal.x;
    }

    (skinned_pos, skinned_normal)
}

/// Evaluates deterministic FK pose from root to tip and produces 64-joint `SkinningUniforms`.
pub fn evaluate_hand_rig(
    skeleton: &HandRigSkeleton,
    pose: &HandPoseState,
    turntable: &TurntableDeg,
) -> HandEvalOutput {
    let joint_count = skeleton.joints.len().min(MAX_JOINTS);
    let root_q = Quat::from_euler(
        glam::EulerRot::YXZ,
        turntable.yaw.to_radians(),
        turntable.pitch.to_radians(),
        turntable.roll.to_radians(),
    )
    .normalize();
    let root_rot = Mat4::from_quat(root_q);
    // Reflection mirror_left is NEVER baked into rigid dual quaternions; apply M_x * R_tt * M_x
    // before post-skinning M_x in WGSL so MirrorX * (pre_rot * dq) == R_tt * MirrorX * dq.
    let pre_rot_q = if pose.mirror_left {
        Quat::from_xyzw(root_q.x, -root_q.y, -root_q.z, root_q.w).normalize()
    } else {
        root_q
    };
    let pre_rot_mat = Mat4::from_quat(pre_rot_q);
    let pre_rot_fallback = DualQuat::from_rotation_translation(pre_rot_q.to_array(), [0.0; 3]);
    let mirror_mat = if pose.mirror_left {
        Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))
    } else {
        Mat4::IDENTITY
    };
    let root_pre = Mat4::from_cols_array_2d(&skeleton.root_pre_transform);
    let m_norm = Mat4::from_cols_array_2d(&skeleton.norm_matrix);
    let m_norm_inv = Mat4::from_cols_array_2d(&skeleton.norm_inv_matrix);

    let mut world_pose = vec![Mat4::IDENTITY; skeleton.joints.len()];
    let mut visited = vec![false; skeleton.joints.len()];
    for &idx in &skeleton.topo_order {
        if idx >= skeleton.joints.len() {
            continue;
        }
        let j = &skeleton.joints[idx];
        let rest_q = Quat::from_xyzw(
            j.rest_rotation[0],
            j.rest_rotation[1],
            j.rest_rotation[2],
            j.rest_rotation[3],
        )
        .normalize();
        let delta_q = compute_joint_delta_quat(j, pose);
        let local_m = Mat4::from_scale_rotation_translation(
            Vec3::from_array(j.rest_scale),
            (rest_q * delta_q).normalize(),
            Vec3::from_array(j.rest_translation),
        );
        let parent_m = match j.parent {
            Some(p) if p < skeleton.joints.len() && visited[p] => world_pose[p],
            _ => root_pre,
        };
        world_pose[idx] = parent_m * local_m;
        visited[idx] = true;
    }

    let mut skinning = SkinningUniforms::default();
    let mirror_flag = if pose.mirror_left { SKIN_FLAG_MIRROR_X } else { 0 };
    skinning.skin_meta = [joint_count as u32, RIG_TIER_SKINNED_64, mirror_flag, 0];

    let view_xform = root_rot * mirror_mat * m_norm;
    let mut joint_world_positions = Vec::with_capacity(skeleton.joints.len());
    let mut finger_joint_indices = [[None; 4]; 5];

    for (i, j) in skeleton.joints.iter().enumerate() {
        let posed_world = view_xform * world_pose[i];
        let pos = posed_world.w_axis.truncate();
        let safe_pos = if pos.is_finite() { pos } else { Vec3::ZERO };
        joint_world_positions.push(safe_pos.to_array());

        if i < joint_count {
            let ibm = Mat4::from_cols_array_2d(&j.inverse_bind_matrix);
            let skin_m_rigid = pre_rot_mat * m_norm * world_pose[i] * ibm * m_norm_inv;
            let dq = dual_quat_from_rigid_mat4(skin_m_rigid);
            if dq.real.iter().all(|v| v.is_finite()) && dq.dual.iter().all(|v| v.is_finite()) {
                skinning.joint_dual_quats[i] = dq;
            } else {
                skinning.joint_dual_quats[i] = pre_rot_fallback;
            }
        }

        if let Some(jid) = j.joint_id {
            match jid {
                HandJointId::PalmThumb => finger_joint_indices[0][0] = Some(i),
                HandJointId::Thumb01 => finger_joint_indices[0][1] = Some(i),
                HandJointId::Thumb02 => finger_joint_indices[0][2] = Some(i),
                HandJointId::Thumb03 => finger_joint_indices[0][3] = Some(i),
                HandJointId::Index01 => finger_joint_indices[1][0] = Some(i),
                HandJointId::Index02 => finger_joint_indices[1][1] = Some(i),
                HandJointId::Index03 => finger_joint_indices[1][2] = Some(i),
                HandJointId::Middle01 => finger_joint_indices[2][0] = Some(i),
                HandJointId::Middle02 => finger_joint_indices[2][1] = Some(i),
                HandJointId::Middle03 => finger_joint_indices[2][2] = Some(i),
                HandJointId::Ring01 => finger_joint_indices[3][0] = Some(i),
                HandJointId::Ring02 => finger_joint_indices[3][1] = Some(i),
                HandJointId::Ring03 => finger_joint_indices[3][2] = Some(i),
                HandJointId::Pinky01 => finger_joint_indices[4][0] = Some(i),
                HandJointId::Pinky02 => finger_joint_indices[4][1] = Some(i),
                HandJointId::Pinky03 => finger_joint_indices[4][2] = Some(i),
                _ => {}
            }
        }
    }

    let mut finger_tip_world_positions = [None; 5];
    for (fi, slots) in finger_joint_indices.iter().enumerate() {
        let (prev_opt, dist_opt) = if fi == 0 {
            (slots[2], slots[3])
        } else {
            (slots[1], slots[2])
        };
        if let (Some(prev_idx), Some(dist_idx)) = (prev_opt, dist_opt) {
            let dist_world = view_xform * world_pose[dist_idx];
            let dist_twist = safe_unit_axis(skeleton.joints[dist_idx].local_twist_axis, Vec3::Y);
            let dist_dir = dist_world.transform_vector3(dist_twist).normalize_or_zero();
            let p_prev = Vec3::from_array(joint_world_positions[prev_idx]);
            let p_dist = Vec3::from_array(joint_world_positions[dist_idx]);
            let seg_len = (p_dist - p_prev).length() * 0.85;
            let tip = if dist_dir.length_squared() > 1e-6 {
                p_dist + dist_dir * seg_len
            } else {
                p_dist + (p_dist - p_prev) * 0.85
            };
            if tip.is_finite() {
                finger_tip_world_positions[fi] = Some(tip.to_array());
            }
        }
    }

    HandEvalOutput {
        skinning,
        joint_world_positions,
        finger_joint_indices,
        finger_tip_world_positions,
    }
}

/// Projects posed finger chains (`MCP -> PIP -> DIP -> Tip`) into logical screen pixels for 1D finger drag.
pub fn project_hand_finger_capsules(
    eval: &HandEvalOutput,
    state: &HeliodonState,
    view_w: f32,
    view_h: f32,
) -> Vec<ProjectedFingerCapsule> {
    let vp_3d = viewport_3d_rect(
        view_w.max(1.0).round() as u32,
        view_h.max(1.0).round() as u32,
        state.reference.view_mode,
        state.reference.split_pos,
    );
    let rx = vp_3d.x as f32;
    let ry = vp_3d.y as f32;
    let w = vp_3d.w as f32;
    let h = vp_3d.h as f32;
    let cam_u = StateController::build_camera_uniforms_from(state, vp_3d.w, vp_3d.h, 1.0);
    let view_proj = Mat4::from_cols_array_2d(&cam_u.view_proj);
    let view = Mat4::from_cols_array_2d(&cam_u.view);
    let flip_h = state.camera.flip_h;

    let project_pt = |wp: Vec3| -> Option<([f32; 2], f32)> {
        let clip = view_proj * Vec4::new(wp.x, wp.y, wp.z, 1.0);
        if clip.w.abs() <= 1e-5 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        let mut sx = (ndc.x * 0.5 + 0.5) * w;
        if flip_h {
            sx = w - sx;
        }
        let sy = (0.5 - ndc.y * 0.5) * h;
        let view_z = (view * Vec4::new(wp.x, wp.y, wp.z, 1.0)).z;
        Some(([rx + sx, ry + sy], -view_z))
    };

    let mut capsules = Vec::with_capacity(5);
    for (fi, joints) in eval.finger_joint_indices.iter().enumerate() {
        let mut world_pts = Vec::new();
        for slot in joints.iter().flatten() {
            if let Some(p) = eval.joint_world_positions.get(*slot) {
                world_pts.push(Vec3::from_array(*p));
            }
        }
        if let Some(tip) = eval.finger_tip_world_positions.get(fi).and_then(|t| *t) {
            world_pts.push(Vec3::from_array(tip));
        } else if world_pts.len() >= 2 {
            // Extrapolate fingertip beyond the distal joint along the last phalanx axis.
            let last = world_pts[world_pts.len() - 1];
            let prev = world_pts[world_pts.len() - 2];
            let ext = (last - prev) * 0.85;
            world_pts.push(last + ext);
        }

        let mut pts = Vec::with_capacity(world_pts.len());
        let mut depth_acc = 0.0_f32;
        let mut depth_count = 0_u32;
        for wp in world_pts {
            if let Some((xy, d)) = project_pt(wp) {
                pts.push(xy);
                depth_acc += d;
                depth_count += 1;
            }
        }
        if pts.len() >= 2 {
            capsules.push(ProjectedFingerCapsule {
                finger: fi as u8,
                points: pts,
                depth: depth_acc / depth_count.max(1) as f32,
            });
        }
    }
    capsules
}

struct PrecomputedThumbNode {
    joint_idx: usize,
    rest_q: Quat,
    rest_scale: Vec3,
    rest_translation: Vec3,
    flex_ax: Vec3,
    splay_ax: Vec3,
    twist_ax: Vec3,
}

struct FastThumbIkContext {
    view_xform: Mat4,
    pre_thumb_mat: Mat4,
    thumb_nodes: [Option<PrecomputedThumbNode>; 4],
    thumb_count: usize,
    t3_twist: Vec3,
    base_macro_curl: f32,
    macro_lift: f32,
    macro_sweep: f32,
    macro_pron: f32,
    thumb_ov_curl: f32,
    thumb_ov_twist: f32,
    lim: bool,
}

impl FastThumbIkContext {
    fn new(skeleton: &HandRigSkeleton, pose: &HandPoseState, turntable: &TurntableDeg) -> Option<Self> {
        let mut idx_palm = None;
        let mut idx_t1 = None;
        let mut idx_t2 = None;
        let mut idx_t3 = None;
        for (i, j) in skeleton.joints.iter().enumerate() {
            match j.joint_id {
                Some(HandJointId::PalmThumb) => idx_palm = Some(i),
                Some(HandJointId::Thumb01) => idx_t1 = Some(i),
                Some(HandJointId::Thumb02) => idx_t2 = Some(i),
                Some(HandJointId::Thumb03) => idx_t3 = Some(i),
                _ => {}
            }
        }
        let t3_idx = idx_t3?;
        let _t2_idx = idx_t2?;
        let _cmc_idx = idx_palm.or(idx_t1)?;

        // Collect root -> Thumb03 ancestor chain on stack (max 16 joints).
        let mut chain_rev = [0usize; 16];
        let mut chain_len = 0usize;
        let mut cur = Some(t3_idx);
        let mut guard = 0usize;
        while let Some(idx) = cur {
            if chain_len >= 16 {
                return None;
            }
            chain_rev[chain_len] = idx;
            chain_len += 1;
            cur = skeleton.joints[idx].parent;
            guard += 1;
            if guard > skeleton.joints.len().max(1) {
                break;
            }
        }

        let root_q = Quat::from_euler(
            glam::EulerRot::YXZ,
            turntable.yaw.to_radians(),
            turntable.pitch.to_radians(),
            turntable.roll.to_radians(),
        )
        .normalize();
        let root_rot = Mat4::from_quat(root_q);
        let mirror_mat = if pose.mirror_left {
            Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))
        } else {
            Mat4::IDENTITY
        };
        let root_pre = Mat4::from_cols_array_2d(&skeleton.root_pre_transform);
        let m_norm = Mat4::from_cols_array_2d(&skeleton.norm_matrix);
        let view_xform = root_rot * mirror_mat * m_norm;

        let mut pre_thumb_mat = root_pre;
        let mut thumb_started = false;
        let mut thumb_nodes: [Option<PrecomputedThumbNode>; 4] = [None, None, None, None];
        let mut thumb_count = 0usize;

        for rev_i in (0..chain_len).rev() {
            let idx = chain_rev[rev_i];
            let j = &skeleton.joints[idx];
            let is_thumb_joint = matches!(
                j.joint_id,
                Some(HandJointId::PalmThumb | HandJointId::Thumb01 | HandJointId::Thumb02 | HandJointId::Thumb03)
            );
            let rest_q = Quat::from_xyzw(
                j.rest_rotation[0],
                j.rest_rotation[1],
                j.rest_rotation[2],
                j.rest_rotation[3],
            )
            .normalize();
            let rest_scale = Vec3::from_array(j.rest_scale);
            let rest_translation = Vec3::from_array(j.rest_translation);

            if !thumb_started && !is_thumb_joint {
                let delta_q = compute_joint_delta_quat(j, pose);
                let local_m = Mat4::from_scale_rotation_translation(
                    rest_scale,
                    (rest_q * delta_q).normalize(),
                    rest_translation,
                );
                pre_thumb_mat *= local_m;
            } else {
                thumb_started = true;
                if thumb_count >= 4 {
                    return None;
                }
                thumb_nodes[thumb_count] = Some(PrecomputedThumbNode {
                    joint_idx: idx,
                    rest_q,
                    rest_scale,
                    rest_translation,
                    flex_ax: safe_unit_axis(j.local_flex_axis, Vec3::NEG_X),
                    splay_ax: safe_unit_axis(j.local_splay_axis, Vec3::Z),
                    twist_ax: safe_unit_axis(j.local_twist_axis, Vec3::Y),
                });
                thumb_count += 1;
            }
        }

        let ov = &pose.fingers[0];
        let (base_macro_curl, macro_lift, macro_sweep, macro_pron) = if ov.pinned {
            (0.0, 0.0, 0.0, 0.0)
        } else {
            (
                pose.curl,
                pose.thumb_opposition * 24.0 + pose.curl * 8.0 - pose.spread.max(0.0) * 5.0,
                pose.thumb_opposition * 11.0 + pose.curl * 5.0 - pose.spread * 16.0,
                pose.thumb_opposition * 26.0 + pose.curl * 6.0,
            )
        };

        Some(Self {
            view_xform,
            pre_thumb_mat,
            thumb_nodes,
            thumb_count,
            t3_twist: safe_unit_axis(skeleton.joints[t3_idx].local_twist_axis, Vec3::Y),
            base_macro_curl,
            macro_lift,
            macro_sweep,
            macro_pron,
            thumb_ov_curl: ov.curl,
            thumb_ov_twist: ov.twist,
            lim: pose.anatomical_limits,
        })
    }

    #[inline]
    fn eval_tip(&self, skeleton: &HandRigSkeleton, angles: [f32; 4]) -> Option<Vec3> {
        let [mcp_deg, splay_deg, pip_deg, dip_deg] = angles;
        let lim = self.lim;
        let cmc_lift = clamp_opt(self.macro_lift + mcp_deg, -15.0, 38.0, lim);
        let cmc_sweep = clamp_opt(
            self.macro_sweep + self.thumb_ov_curl * 10.0 - splay_deg,
            -25.0,
            26.0,
            lim,
        );
        let coupled_lift_pron = mcp_deg.max(0.0) * 0.20;
        let cmc_pron = clamp_opt(
            self.macro_pron + coupled_lift_pron + self.thumb_ov_twist,
            -20.0,
            42.0,
            lim,
        );

        let mut cur_mat = self.pre_thumb_mat;
        let mut p_t2 = cur_mat.w_axis.truncate();
        let mut p_t3_mat = cur_mat;

        for node in self.thumb_nodes[..self.thumb_count].iter().flatten() {
            let j = &skeleton.joints[node.joint_idx];
            let delta_q = match j.joint_id {
                Some(HandJointId::PalmThumb) => {
                    Quat::from_axis_angle(node.flex_ax, (cmc_sweep * 0.15).to_radians())
                        * Quat::from_axis_angle(node.splay_ax, (cmc_lift * 0.15).to_radians())
                        * Quat::from_axis_angle(node.twist_ax, (-cmc_pron * 0.25).to_radians())
                }
                Some(HandJointId::Thumb01) => {
                    Quat::from_axis_angle(node.flex_ax, (cmc_sweep * 0.85).to_radians())
                        * Quat::from_axis_angle(node.splay_ax, (cmc_lift * 0.85).to_radians())
                        * Quat::from_axis_angle(node.twist_ax, (-cmc_pron * 0.75).to_radians())
                }
                Some(HandJointId::Thumb02) => {
                    let mcp_val = clamp_opt(
                        self.base_macro_curl * 20.0 + self.thumb_ov_curl * 34.0 + pip_deg,
                        -15.0,
                        55.0,
                        lim,
                    );
                    Quat::from_axis_angle(node.flex_ax, mcp_val.to_radians())
                }
                Some(HandJointId::Thumb03) => {
                    let ip_val = clamp_opt(
                        self.base_macro_curl * 12.0 + self.thumb_ov_curl * 42.0 + dip_deg,
                        -15.0,
                        70.0,
                        lim,
                    );
                    Quat::from_axis_angle(node.flex_ax, ip_val.to_radians())
                }
                _ => Quat::IDENTITY,
            };
            cur_mat *= Mat4::from_scale_rotation_translation(
                node.rest_scale,
                (node.rest_q * delta_q).normalize(),
                node.rest_translation,
            );
            match j.joint_id {
                Some(HandJointId::Thumb02) => p_t2 = (self.view_xform * cur_mat).w_axis.truncate(),
                Some(HandJointId::Thumb03) => p_t3_mat = self.view_xform * cur_mat,
                _ => {}
            }
        }

        let p_t3 = p_t3_mat.w_axis.truncate();
        let t3_dir = p_t3_mat.transform_vector3(self.t3_twist).normalize_or_zero();
        let seg_len = (p_t3 - p_t2).length() * 0.85;
        let tip = if t3_dir.length_squared() > 1e-6 {
            p_t3 + t3_dir * seg_len
        } else {
            p_t3 + (p_t3 - p_t2) * 0.85
        };
        if tip.is_finite() { Some(tip) } else { None }
    }
}

fn eval_thumb_tip_and_cmc_world(
    skeleton: &HandRigSkeleton,
    pose: &HandPoseState,
    turntable: &TurntableDeg,
) -> Option<(Vec3, Vec3)> {
    let mut idx_palm = None;
    let mut idx_t1 = None;
    let mut idx_t2 = None;
    let mut idx_t3 = None;
    for (i, j) in skeleton.joints.iter().enumerate() {
        match j.joint_id {
            Some(HandJointId::PalmThumb) => idx_palm = Some(i),
            Some(HandJointId::Thumb01) => idx_t1 = Some(i),
            Some(HandJointId::Thumb02) => idx_t2 = Some(i),
            Some(HandJointId::Thumb03) => idx_t3 = Some(i),
            _ => {}
        }
    }
    let t3_idx = idx_t3?;
    let t2_idx = idx_t2?;
    let cmc_idx = idx_palm.or(idx_t1)?;

    let mut chain = [0usize; 16];
    let mut chain_len = 0usize;
    let mut cur = Some(t3_idx);
    let mut guard = 0usize;
    while let Some(idx) = cur {
        if chain_len >= 16 {
            break;
        }
        chain[chain_len] = idx;
        chain_len += 1;
        cur = skeleton.joints[idx].parent;
        guard += 1;
        if guard > skeleton.joints.len().max(1) {
            break;
        }
    }

    let root_q = Quat::from_euler(
        glam::EulerRot::YXZ,
        turntable.yaw.to_radians(),
        turntable.pitch.to_radians(),
        turntable.roll.to_radians(),
    )
    .normalize();
    let root_rot = Mat4::from_quat(root_q);
    let mirror_mat = if pose.mirror_left {
        Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))
    } else {
        Mat4::IDENTITY
    };
    let root_pre = Mat4::from_cols_array_2d(&skeleton.root_pre_transform);
    let m_norm = Mat4::from_cols_array_2d(&skeleton.norm_matrix);
    let view_xform = root_rot * mirror_mat * m_norm;

    let mut cur_m = root_pre;
    let mut cmc_mat = root_pre;
    let mut t2_mat = root_pre;
    let mut t3_mat = root_pre;
    for rev_i in (0..chain_len).rev() {
        let idx = chain[rev_i];
        let j = &skeleton.joints[idx];
        let rest_q = Quat::from_xyzw(
            j.rest_rotation[0],
            j.rest_rotation[1],
            j.rest_rotation[2],
            j.rest_rotation[3],
        )
        .normalize();
        let delta_q = compute_joint_delta_quat(j, pose);
        cur_m *= Mat4::from_scale_rotation_translation(
            Vec3::from_array(j.rest_scale),
            (rest_q * delta_q).normalize(),
            Vec3::from_array(j.rest_translation),
        );
        if idx == cmc_idx {
            cmc_mat = cur_m;
        }
        if idx == t2_idx {
            t2_mat = cur_m;
        }
        if idx == t3_idx {
            t3_mat = cur_m;
        }
    }

    let p_cmc = (view_xform * cmc_mat).w_axis.truncate();
    let p_t2 = (view_xform * t2_mat).w_axis.truncate();
    let t3_world = view_xform * t3_mat;
    let p_t3 = t3_world.w_axis.truncate();
    let t3_twist = safe_unit_axis(skeleton.joints[t3_idx].local_twist_axis, Vec3::Y);
    let t3_dir = t3_world.transform_vector3(t3_twist).normalize_or_zero();
    let seg_len = (p_t3 - p_t2).length() * 0.85;
    let tip = if t3_dir.length_squared() > 1e-6 {
        p_t3 + t3_dir * seg_len
    } else {
        p_t3 + (p_t3 - p_t2) * 0.85
    };
    if tip.is_finite() && p_cmc.is_finite() {
        Some((tip, p_cmc))
    } else {
        None
    }
}

fn solve_linear_4x4(mut a: [[f32; 4]; 4], mut b: [f32; 4]) -> Option<[f32; 4]> {
    for col in 0..4 {
        let mut pivot_row = col;
        let mut pivot_abs = a[col][col].abs();
        for (row, r_vals) in a.iter().enumerate().skip(col + 1) {
            let v = r_vals[col].abs();
            if v > pivot_abs {
                pivot_abs = v;
                pivot_row = row;
            }
        }
        if pivot_abs < 1e-12 || !pivot_abs.is_finite() {
            return None;
        }
        if pivot_row != col {
            a.swap(col, pivot_row);
            b.swap(col, pivot_row);
        }
        let inv_diag = 1.0 / a[col][col];
        let pivot_vals = a[col];
        for row in (col + 1)..4 {
            let factor = a[row][col] * inv_diag;
            if factor.abs() < 1e-12 {
                continue;
            }
            for (dst, &src) in a[row].iter_mut().zip(pivot_vals.iter()).skip(col) {
                *dst -= factor * src;
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = [0.0_f32; 4];
    for row in (0..4).rev() {
        let mut sum = b[row];
        for k in (row + 1)..4 {
            sum -= a[row][k] * x[k];
        }
        let v = sum / a[row][row];
        if !v.is_finite() {
            return None;
        }
        x[row] = v;
    }
    Some(x)
}

/// Solves 3-joint anatomical thumb IK (`[mcp_deg, splay, pip_deg, dip_deg]`) toward a 3D world-space
/// target and writes the solved angles into `pose.fingers[0]`, respecting `anatomical_limits`.
pub fn solve_thumb_ik_world(
    skeleton: &HandRigSkeleton,
    pose: &mut HandPoseState,
    turntable: &TurntableDeg,
    target_world: Vec3,
) -> f32 {
    if !target_world.is_finite() {
        return 0.0;
    }
    let lim = pose.anatomical_limits;
    let bounds: [(f32, f32); 4] = if lim {
        [(-15.0, 38.0), (-25.0, 25.0), (-15.0, 55.0), (-15.0, 70.0)]
    } else {
        [(-175.0, 175.0); 4]
    };
    let clamp_q = |q: [f32; 4]| -> [f32; 4] {
        [
            q[0].clamp(bounds[0].0, bounds[0].1),
            q[1].clamp(bounds[1].0, bounds[1].1),
            q[2].clamp(bounds[2].0, bounds[2].1),
            q[3].clamp(bounds[3].0, bounds[3].1),
        ]
    };

    let q_init = clamp_q([
        pose.fingers[0].mcp_deg,
        pose.fingers[0].splay,
        pose.fingers[0].pip_deg,
        pose.fingers[0].dip_deg,
    ]);
    let mut q = q_init;

    let Some(ik_ctx) = FastThumbIkContext::new(skeleton, pose, turntable) else {
        return 0.0;
    };

    let Some(mut cur_tip) = ik_ctx.eval_tip(skeleton, q) else {
        return 0.0;
    };

    let w_stay = [1.5e-7_f32, 1.5e-7, 3.5e-7, 3.5e-7];
    let w_bio = 4.0e-7_f32;
    let bio_v = [0.0_f32, 0.0, -1.25, 1.0];

    let eval_cost = |tip: Vec3, angles: [f32; 4]| -> f32 {
        let r = tip - target_world;
        let mut cost = 0.5 * r.length_squared();
        for i in 0..4 {
            let d = angles[i] - q_init[i];
            cost += 0.5 * w_stay[i] * d * d;
        }
        let bio = angles[3] - 1.25 * angles[2];
        cost + 0.5 * w_bio * bio * bio
    };

    let mut cur_cost = eval_cost(cur_tip, q);
    let mut lambda = 1e-6_f32;
    let eps = 0.25_f32;

    for _ in 0..20 {
        let r = cur_tip - target_world;
        if r.length() < 1e-4 {
            break;
        }

        let mut jac = [Vec3::ZERO; 4];
        for i in 0..4 {
            let mut q_p = q;
            q_p[i] = (q[i] + eps).clamp(bounds[i].0, bounds[i].1);
            let mut q_m = q;
            q_m[i] = (q[i] - eps).clamp(bounds[i].0, bounds[i].1);
            let span = q_p[i] - q_m[i];
            if span.abs() > 1e-4 {
                if let (Some(tp), Some(tm)) = (ik_ctx.eval_tip(skeleton, q_p), ik_ctx.eval_tip(skeleton, q_m)) {
                    jac[i] = (tp - tm) / span;
                }
            }
        }

        let mut h = [[0.0_f32; 4]; 4];
        let mut g = [0.0_f32; 4];
        let bio_res = q[3] - 1.25 * q[2];
        for i in 0..4 {
            g[i] = -(jac[i].dot(r) + w_stay[i] * (q[i] - q_init[i]) + w_bio * bio_res * bio_v[i]);
            for j in 0..4 {
                h[i][j] = jac[i].dot(jac[j]) + w_bio * bio_v[i] * bio_v[j];
            }
            h[i][i] += w_stay[i] + lambda;
        }

        let Some(mut step) = solve_linear_4x4(h, g) else {
            lambda *= 4.0;
            continue;
        };

        let max_step = step.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        if max_step < 1e-3 {
            break;
        }
        if max_step > 18.0 {
            let s = 18.0 / max_step;
            for v in &mut step {
                *v *= s;
            }
        }

        let cand = clamp_q([
            q[0] + step[0],
            q[1] + step[1],
            q[2] + step[2],
            q[3] + step[3],
        ]);
        if let Some(cand_tip) = ik_ctx.eval_tip(skeleton, cand) {
            let cand_cost = eval_cost(cand_tip, cand);
            if cand_cost <= cur_cost {
                q = cand;
                cur_tip = cand_tip;
                cur_cost = cand_cost;
                lambda = (lambda * 0.4).max(1e-8);
            } else {
                lambda = (lambda * 4.0).min(1e1);
            }
        } else {
            lambda = (lambda * 4.0).min(1e1);
        }
    }

    if q.iter().all(|v| v.is_finite()) {
        pose.fingers[0].mcp_deg = q[0];
        pose.fingers[0].splay = q[1];
        pose.fingers[0].pip_deg = q[2];
        pose.fingers[0].dip_deg = q[3];
    }

    (cur_tip - target_world).length()
}

/// Solves viewport-space 2D/depth thumb IK drag, optionally snapping gently to non-thumb
/// fingertips for Pinch/OK poses when `!shift_held`.
#[allow(clippy::too_many_arguments)]
pub fn solve_thumb_ik_screen_drag(
    skeleton: &HandRigSkeleton,
    state: &mut HeliodonState,
    cursor_x: f32,
    cursor_y: f32,
    view_w: f32,
    view_h: f32,
    shift_held: bool,
    depth_offset: f32,
    anchor_depth: Option<f32>,
) -> ThumbIkSolveInfo {
    let vp_3d = viewport_3d_rect(
        view_w.max(1.0).round() as u32,
        view_h.max(1.0).round() as u32,
        state.reference.view_mode,
        state.reference.split_pos,
    );
    let rx = vp_3d.x as f32;
    let ry = vp_3d.y as f32;
    let w = vp_3d.w as f32;
    let h = vp_3d.h as f32;
    let local_cursor_x = cursor_x - rx;
    let local_cursor_y = cursor_y - ry;
    let cam_u = StateController::build_camera_uniforms_from(state, vp_3d.w, vp_3d.h, 1.0);
    let view = Mat4::from_cols_array_2d(&cam_u.view);
    let view_inv = view.inverse();
    let view_proj = Mat4::from_cols_array_2d(&cam_u.view_proj);
    let inv_view_proj = Mat4::from_cols_array_2d(&cam_u.inv_view_proj);
    let flip_h = state.camera.flip_h;

    let project_pt = |wp: Vec3| -> Option<([f32; 2], f32)> {
        let clip = view_proj * Vec4::new(wp.x, wp.y, wp.z, 1.0);
        if clip.w.abs() <= 1e-5 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        let mut sx = (ndc.x * 0.5 + 0.5) * w;
        if flip_h {
            sx = w - sx;
        }
        let sy = (0.5 - ndc.y * 0.5) * h;
        let view_z = (view * Vec4::new(wp.x, wp.y, wp.z, 1.0)).z;
        Some(([rx + sx, ry + sy], -view_z))
    };

    let eval_before = evaluate_hand_rig(skeleton, &state.asset.hand_pose, &state.asset.turntable_deg);
    let mut cur_tip_w = Vec3::ZERO;
    if let Some(tip) = eval_before.finger_tip_world_positions[0] {
        cur_tip_w = Vec3::from_array(tip);
    } else if let Some((t, _)) =
        eval_thumb_tip_and_cmc_world(skeleton, &state.asset.hand_pose, &state.asset.turntable_deg)
    {
        cur_tip_w = t;
    }

    let cmc_w = eval_before.finger_joint_indices[0][0]
        .or(eval_before.finger_joint_indices[0][1])
        .and_then(|idx| eval_before.joint_world_positions.get(idx))
        .map(|p| Vec3::from_array(*p))
        .unwrap_or(cur_tip_w);

    let (cur_tip_screen, cur_depth) = project_pt(cur_tip_w).unwrap_or(([cursor_x, cursor_y], 2.0));
    let target_depth = (anchor_depth.unwrap_or(cur_depth) + depth_offset).clamp(0.15, 25.0);

    // Unproject cursor ray onto view-space plane z_view = -target_depth.
    let unflip_x = if flip_h { w - local_cursor_x } else { local_cursor_x };
    let ndc_x = (unflip_x / w) * 2.0 - 1.0;
    let ndc_y = 1.0 - (local_cursor_y / h) * 2.0;
    let near_c = inv_view_proj * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
    let far_c = inv_view_proj * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
    let near_w = if near_c.w.abs() > 1e-6 {
        near_c.truncate() / near_c.w
    } else {
        cur_tip_w
    };
    let far_w = if far_c.w.abs() > 1e-6 {
        far_c.truncate() / far_c.w
    } else {
        cur_tip_w
    };
    let near_v = (view * Vec4::new(near_w.x, near_w.y, near_w.z, 1.0)).truncate();
    let far_v = (view * Vec4::new(far_w.x, far_w.y, far_w.z, 1.0)).truncate();
    let vz_span = far_v.z - near_v.z;
    let mut target_world = if vz_span.abs() > 1e-6 {
        let t = ((-target_depth - near_v.z) / vz_span).clamp(0.0, 1.0);
        let hit_v = near_v + (far_v - near_v) * t;
        (view_inv * Vec4::new(hit_v.x, hit_v.y, hit_v.z, 1.0)).truncate()
    } else {
        cur_tip_w
    };

    // Gentle magnetic snap onto non-thumb fingertips for Pinch/OK poses when Shift is not held.
    let mut snapped_finger = None;
    if !shift_held {
        let mut best_dist_px = 20.0_f32;
        for fi in 1..5 {
            let slots = eval_before.finger_joint_indices[fi];
            let finger_tip = eval_before.finger_tip_world_positions[fi]
                .map(Vec3::from_array)
                .or_else(|| match (slots[1], slots[2]) {
                    (Some(i_pip), Some(i_dist)) => {
                        let p_pip = Vec3::from_array(eval_before.joint_world_positions[i_pip]);
                        let p_dist = Vec3::from_array(eval_before.joint_world_positions[i_dist]);
                        Some(p_dist + (p_dist - p_pip) * 0.85)
                    }
                    _ => None,
                });
            if let Some(finger_tip) = finger_tip {
                if (finger_tip - cmc_w).length() > 0.44 {
                    continue;
                }
                if let Some(([sx, sy], _)) = project_pt(finger_tip) {
                    let d_px = ((sx - cursor_x).powi(2) + (sy - cursor_y).powi(2)).sqrt();
                    if d_px <= best_dist_px {
                        best_dist_px = d_px;
                        snapped_finger = Some(fi as u8);
                        target_world =
                            finger_tip + (cmc_w - finger_tip).normalize_or_zero() * 0.032;
                    }
                }
            }
        }
    }

    let reach_error = solve_thumb_ik_world(
        skeleton,
        &mut state.asset.hand_pose,
        &state.asset.turntable_deg,
        target_world,
    );

    let final_tip_w =
        eval_thumb_tip_and_cmc_world(skeleton, &state.asset.hand_pose, &state.asset.turntable_deg)
            .map(|(t, _)| t)
            .unwrap_or(cur_tip_w);
    let (tip_screen, tip_view_depth) = project_pt(final_tip_w).unwrap_or((cur_tip_screen, cur_depth));
    let (target_screen, _) = project_pt(target_world).unwrap_or(([cursor_x, cursor_y], cur_depth));

    ThumbIkSolveInfo {
        tip_screen,
        target_screen,
        tip_view_depth,
        snapped_finger,
        reach_error,
    }
}

/// Returns the recommended built-in hand pose preset ID for a working prop.
pub fn recommended_hand_preset_for_prop(asset_id: &str) -> Option<&'static str> {
    match asset_id {
        "prop_pen" => Some("pinch"),
        "prop_sphere" => Some("grasp"),
        "prop_cup" => Some("cup"),
        _ => None,
    }
}

/// Returns the default hand socket (`Palm` / `Pinch`) for a working prop.
pub fn default_socket_for_prop(asset_id: &str) -> HandSocketKind {
    match asset_id {
        "prop_pen" => HandSocketKind::Pinch,
        "prop_sphere" | "prop_cup" => HandSocketKind::Palm,
        _ => HandSocketKind::None,
    }
}

/// Ergonomic local offset/rotation aligning a working prop into the hand socket frame.
pub fn prop_socket_local_transform(asset_id: &str, socket: HandSocketKind) -> Mat4 {
    match (asset_id, socket) {
        ("prop_pen", HandSocketKind::Pinch) => Mat4::from_rotation_translation(
            Quat::from_euler(
                glam::EulerRot::YXZ,
                0.0,
                (-18.0_f32).to_radians(),
                (-12.0_f32).to_radians(),
            )
            .normalize(),
            Vec3::new(0.0, 0.04, 0.0),
        ),
        ("prop_sphere", HandSocketKind::Palm) => Mat4::from_translation(Vec3::new(0.0, 0.0, 0.045)),
        ("prop_cup", HandSocketKind::Palm) => Mat4::from_translation(Vec3::new(0.0, 0.015, 0.045)),
        _ => Mat4::IDENTITY,
    }
}

/// Applies direct 1D viewport finger drag (`delta_y` normalized `[-1..1]`):
/// normal drag adjusts `fingers[f].curl`; `shift_held` adjusts `splay` (or `thumb_opposition` + `splay` for thumb).
pub fn apply_finger_drag(
    pose: &mut HandPoseState,
    finger: HandFinger,
    delta_y: f32,
    shift_held: bool,
) -> Result<(), StateError> {
    if !delta_y.is_finite() {
        return Err(StateError::Validation(
            "finger drag delta_y must be finite".into(),
        ));
    }
    let idx = finger.index();
    if shift_held {
        if finger == HandFinger::Thumb {
            let next_opp = pose.thumb_opposition + delta_y * 1.4;
            pose.set_param("thumb_opposition", next_opp, None)?;
            let next_splay = pose.fingers[0].splay + delta_y * 28.0;
            pose.set_param("splay", next_splay, Some(HandFinger::Thumb))?;
        } else {
            let next_splay = pose.fingers[idx].splay + delta_y * 32.0;
            pose.set_param("splay", next_splay, Some(finger))?;
        }
    } else {
        let next_curl = pose.fingers[idx].curl + delta_y * 1.8;
        pose.set_param("curl", next_curl, Some(finger))?;
    }
    Ok(())
}

/// Computes a strictly right-handed (`det > 0`) world-space transform for a `Palm` or `Pinch`
/// hand socket so props attached to either right or mirrored left (`SKIN_FLAG_MIRROR_X`) hands
/// follow posed wrist/finger motion without inverted winding or NaNs.
pub fn compute_hand_socket_transform(
    skeleton: &HandRigSkeleton,
    socket: HandSocketKind,
    hand_pose: &HandPoseState,
    hand_slot_world: Mat4,
) -> Option<Mat4> {
    if socket == HandSocketKind::None || !hand_slot_world.is_finite() {
        return None;
    }

    let eval = evaluate_hand_rig(skeleton, hand_pose, &TurntableDeg::default());
    let find_joint = |jid: HandJointId| -> Option<Vec3> {
        skeleton
            .joints
            .iter()
            .position(|j| j.joint_id == Some(jid))
            .and_then(|idx| eval.joint_world_positions.get(idx))
            .map(|p| Vec3::from_array(*p))
            .filter(|v| v.is_finite())
    };

    let wrist = find_joint(HandJointId::Wrist).unwrap_or(Vec3::ZERO);
    let idx_mcp = find_joint(HandJointId::Index01).unwrap_or(wrist + Vec3::new(0.05, 0.16, 0.0));
    let mid_mcp = find_joint(HandJointId::Middle01).unwrap_or(wrist + Vec3::new(0.0, 0.18, 0.0));
    let ring_mcp = find_joint(HandJointId::Ring01).unwrap_or(wrist + Vec3::new(-0.04, 0.16, 0.0));
    let pinky_mcp = find_joint(HandJointId::Pinky01).unwrap_or(wrist + Vec3::new(-0.08, 0.14, 0.0));
    let thumb_cmc = find_joint(HandJointId::Thumb01)
        .or_else(|| find_joint(HandJointId::PalmThumb))
        .unwrap_or(wrist + Vec3::new(0.07, 0.06, 0.0));
    let thumb_tip = eval.finger_tip_world_positions[0]
        .map(Vec3::from_array)
        .filter(|v| v.is_finite())
        .or_else(|| find_joint(HandJointId::Thumb03))
        .unwrap_or(thumb_cmc + Vec3::new(0.04, 0.12, 0.06));
    let index_tip = eval.finger_tip_world_positions[1]
        .map(Vec3::from_array)
        .filter(|v| v.is_finite())
        .or_else(|| find_joint(HandJointId::Index03))
        .unwrap_or(idx_mcp + Vec3::new(0.0, 0.16, 0.04));

    let (local_anchor, _, mut e_y, mut e_z) = match socket {
        HandSocketKind::None => return None,
        HandSocketKind::Palm => {
            let mut ey = (mid_mcp - wrist).normalize_or_zero();
            if ey.length_squared() < 1e-6 {
                ey = Vec3::Y;
            }
            let across = idx_mcp - pinky_mcp;
            let mut palm_dir = across.cross(ey);
            if hand_pose.mirror_left {
                palm_dir = -palm_dir;
            }
            if palm_dir.length_squared() < 1e-6 {
                palm_dir = Vec3::Z;
            }
            // Orient palm normal toward flexed finger side when discernible.
            let flex_probe = 0.5 * (index_tip + thumb_tip) - mid_mcp;
            if flex_probe.dot(palm_dir) < 0.0 {
                palm_dir = -palm_dir;
            }
            let ez = palm_dir.normalize();
            let mut ex = ey.cross(ez);
            if ex.length_squared() < 1e-6 {
                let fallback = if ez.x.abs() > 0.9 { Vec3::Y } else { Vec3::X };
                ex = fallback.cross(ez);
            }
            let ex = ex.normalize();
            let ey = ez.cross(ex).normalize();
            let center = wrist * 0.30 + idx_mcp * 0.20 + mid_mcp * 0.30 + ring_mcp * 0.20;
            let anchor = center + ez * 0.04;
            (anchor, ex, ey, ez)
        }
        HandSocketKind::Pinch => {
            let anchor = 0.5 * (thumb_tip + index_tip);
            let web = 0.5 * (idx_mcp + thumb_cmc);
            let mut ey = (web - anchor).normalize_or_zero();
            if ey.length_squared() < 1e-6 {
                ey = Vec3::Y;
            }
            let sep = index_tip - thumb_tip;
            let mut ex_raw = sep - ey * sep.dot(ey);
            if ex_raw.length_squared() < 1e-6 {
                let fallback = if ey.x.abs() > 0.9 { Vec3::Z } else { Vec3::X };
                ex_raw = fallback - ey * fallback.dot(ey);
            }
            let ex = ex_raw.normalize();
            let ez = ex.cross(ey).normalize();
            let ey = ez.cross(ex).normalize();
            (anchor, ex, ey, ez)
        }
    };

    // Enforce orthonormal right-handed local frame (`det == +1.0`).
    e_z = e_z.normalize_or_zero();
    let e_x = e_y.cross(e_z).normalize_or_zero();
    e_y = e_z.cross(e_x).normalize_or_zero();
    let local_basis = Mat3::from_cols(e_x, e_y, e_z);
    if !local_basis.is_finite() || local_basis.determinant() <= 0.5 {
        return Some(Mat4::from_translation(hand_slot_world.transform_point3(local_anchor)));
    }

    // Extract strictly positive-determinant rotation and uniform scale from `hand_slot_world`.
    let hx_raw = hand_slot_world.x_axis.truncate();
    let hy_raw = hand_slot_world.y_axis.truncate();
    let world_scale = hx_raw.length().clamp(0.05, 10.0);
    let hx = hx_raw.normalize_or_zero();
    let hy_orth = (hy_raw - hx * hy_raw.dot(hx)).normalize_or_zero();
    let world_rot = if hx.length_squared() > 1e-6 && hy_orth.length_squared() > 1e-6 {
        let hz = hx.cross(hy_orth).normalize_or_zero();
        let hy = hz.cross(hx).normalize_or_zero();
        Mat3::from_cols(hx, hy, hz)
    } else {
        Mat3::IDENTITY
    };

    let world_basis = world_rot * local_basis;
    let world_origin = hand_slot_world.transform_point3(local_anchor);
    let out = Mat4::from_cols(
        (world_basis.x_axis * world_scale).extend(0.0),
        (world_basis.y_axis * world_scale).extend(0.0),
        (world_basis.z_axis * world_scale).extend(0.0),
        world_origin.extend(1.0),
    );
    if out.is_finite() && out.determinant() > 0.0 {
        Some(out)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{apply_preset_to_state, PresetCategory, PresetFile, PresetSourceApp};
    use crate::uniforms::IDENTITY_MAT4;

    fn make_synthetic_hand_skeleton() -> HandRigSkeleton {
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

        let p_ring = push_joint("palm_ring", HandJointId::PalmRing, Some(wrist), [-0.04, 0.15, 0.0]);
        let r1 = push_joint("ring_01", HandJointId::Ring01, Some(p_ring), [0.0, 0.08, 0.0]);
        let r2 = push_joint("ring_02", HandJointId::Ring02, Some(r1), [0.0, 0.08, 0.0]);
        let _r3 = push_joint("ring_03", HandJointId::Ring03, Some(r2), [0.0, 0.06, 0.0]);

        let p_pinky = push_joint("palm_pinky", HandJointId::PalmPinky, Some(wrist), [-0.09, 0.13, 0.0]);
        let k1 = push_joint("pinky_01", HandJointId::Pinky01, Some(p_pinky), [0.0, 0.07, 0.0]);
        let k2 = push_joint("pinky_02", HandJointId::Pinky02, Some(k1), [0.0, 0.07, 0.0]);
        let _k3 = push_joint("pinky_03", HandJointId::Pinky03, Some(k2), [0.0, 0.05, 0.0]);

        let topo_order = (0..joints.len()).collect();
        HandRigSkeleton {
            joints,
            topo_order,
            root_pre_transform: IDENTITY_MAT4,
            norm_matrix: IDENTITY_MAT4,
            norm_inv_matrix: IDENTITY_MAT4,
            unmapped_joints: Vec::new(),
        }
    }

    #[test]
    fn test_hand_fk_anatomical_limits_and_unlock() {
        let skel = make_synthetic_hand_skeleton();
        let tt = TurntableDeg::default();

        // 1) Extreme angles with anatomical_limits = true must clamp to physiological bounds.
        let mut pose_clamped = HandPoseState {
            anatomical_limits: true,
            wrist_tilt: 150.0,
            ..Default::default()
        };
        pose_clamped.fingers[1].mcp_deg = 160.0;
        pose_clamped.fingers[1].pip_deg = 165.0;
        pose_clamped.fingers[1].dip_deg = 160.0;

        let mut pose_at_max = HandPoseState {
            anatomical_limits: true,
            wrist_tilt: 75.0,
            ..Default::default()
        };
        pose_at_max.fingers[1].mcp_deg = 95.0;
        pose_at_max.fingers[1].pip_deg = 110.0;
        pose_at_max.fingers[1].dip_deg = 85.0;

        let out_clamped = evaluate_hand_rig(&skel, &pose_clamped, &tt);
        let out_max = evaluate_hand_rig(&skel, &pose_at_max, &tt);
        assert_eq!(out_clamped.skinning.joint_dual_quats, out_max.skinning.joint_dual_quats);

        // 2) Disabling anatomical_limits unlocks full unconstrained range cleanly without NaNs.
        let mut pose_unlocked = pose_clamped.clone();
        pose_unlocked.anatomical_limits = false;
        let out_unlocked = evaluate_hand_rig(&skel, &pose_unlocked, &tt);
        assert_ne!(
            out_unlocked.skinning.joint_dual_quats,
            out_clamped.skinning.joint_dual_quats
        );
        for dq in &out_unlocked.skinning.joint_dual_quats {
            assert!(dq.real.iter().all(|v| v.is_finite()));
            assert!(dq.dual.iter().all(|v| v.is_finite()));
        }

        // 3) Pinned finger immunity: pinned index stays fixed when Simple macros change,
        // while unpinned ring finger moves.
        let mut pose_pin_base = HandPoseState::default();
        pose_pin_base.fingers[1].pinned = true;
        pose_pin_base.fingers[1].mcp_deg = 25.0;
        let eval_a = evaluate_hand_rig(&skel, &pose_pin_base, &tt);

        let mut pose_pin_curled = pose_pin_base.clone();
        pose_pin_curled.curl = 0.95;
        pose_pin_curled.spread = 0.85;
        pose_pin_curled.palm_cup = 0.9;
        let eval_b = evaluate_hand_rig(&skel, &pose_pin_curled, &tt);

        // Index joints (indices 7..=9) must remain identical.
        for idx in 7..=9 {
            assert_eq!(
                eval_a.skinning.joint_dual_quats[idx],
                eval_b.skinning.joint_dual_quats[idx],
                "pinned index joint {idx} should not move under Simple macros"
            );
        }
        // Unpinned ring joints (indices 11..=13) must deform.
        assert_ne!(
            eval_a.skinning.joint_dual_quats[11],
            eval_b.skinning.joint_dual_quats[11],
            "unpinned ring finger should respond to Simple macros"
        );
    }

    #[test]
    fn test_dual_quat_identity_and_rigid_roundtrip() {
        let p = Vec3::new(0.18, -0.32, 0.41);
        let n = Vec3::new(0.3, 0.8, -0.5).normalize();
        let identity_dqs = [IDENTITY_DUAL_QUAT; MAX_JOINTS];

        let (p_id, n_id) = skin_vertex_dual_quat(
            &identity_dqs,
            [0, 0, 0, 0],
            [1.0, 0.0, 0.0, 0.0],
            p,
            n,
            false,
        );
        assert!((p_id - p).length() < 1e-6);
        assert!((n_id - n).length() < 1e-6);

        let rot_q = Quat::from_axis_angle(Vec3::new(0.2, 0.9, -0.3).normalize(), 90.0_f32.to_radians());
        let trans = Vec3::new(-0.15, 0.42, 0.27);
        let rig_mat = Mat4::from_rotation_translation(rot_q, trans);
        let mut dqs = [IDENTITY_DUAL_QUAT; MAX_JOINTS];
        dqs[3] = DualQuat::from_rotation_translation(rot_q.to_array(), trans.to_array());

        let (p_dq, n_dq) =
            skin_vertex_dual_quat(&dqs, [3, 0, 0, 0], [1.0, 0.0, 0.0, 0.0], p, n, false);
        let p_ref = rig_mat.transform_point3(p);
        let n_ref = rig_mat.transform_vector3(n).normalize();
        assert!(
            (p_dq - p_ref).length() < 1e-4,
            "90-deg position mismatch: dq={p_dq:?} vs ref={p_ref:?}"
        );
        assert!(
            (n_dq - n_ref).length() < 1e-4,
            "90-deg normal mismatch: dq={n_dq:?} vs ref={n_ref:?}"
        );
    }

    #[test]
    fn test_dual_quat_antipodal_sign_guard() {
        let p = Vec3::new(-0.22, 0.14, 0.35);
        let n = Vec3::new(-0.6, 0.5, 0.6).normalize();
        let rot_q = Quat::from_rotation_x(72.0_f32.to_radians()).normalize();
        let dq_pos = DualQuat::from_rotation_translation(rot_q.to_array(), [0.1, -0.2, 0.3]);
        // Flip every component of q AND d to form the double-cover antipodal twin -dq.
        let dq_neg = DualQuat {
            real: dq_pos.real.map(|v| -v),
            dual: dq_pos.dual.map(|v| -v),
        };

        let mut dqs = [IDENTITY_DUAL_QUAT; MAX_JOINTS];
        dqs[0] = dq_pos;
        dqs[1] = dq_neg;

        let (p_single, n_single) =
            skin_vertex_dual_quat(&dqs, [0, 0, 0, 0], [1.0, 0.0, 0.0, 0.0], p, n, false);
        let (p_blend, n_blend) =
            skin_vertex_dual_quat(&dqs, [0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0], p, n, false);

        assert!(p_blend.is_finite() && n_blend.is_finite());
        assert!((n_blend.length() - 1.0).abs() < 1e-5);
        assert!(
            (p_blend - p_single).length() < 1e-4,
            "antipodal blend collapsed: single={p_single:?} vs blend={p_blend:?}"
        );
        assert!((n_blend - n_single).length() < 1e-4);
    }

    #[test]
    fn test_dual_quat_volume_preservation() {
        // Forearm joint 0 = identity; wrist joint 1 = 80-deg X flexion about pivot (0, 0, 0).
        let pivot = Vec3::ZERO;
        let angle = 80.0_f32.to_radians();
        let wrist_rot = Quat::from_rotation_x(angle);
        let mut dqs = [IDENTITY_DUAL_QUAT; MAX_JOINTS];
        dqs[0] = IDENTITY_DUAL_QUAT;
        dqs[1] = DualQuat::from_rotation_translation(wrist_rot.to_array(), [0.0, 0.0, 0.0]);

        // Vertex at radius r = 0.08 on +Z axis perpendicular to the X bend axis at pivot Y = 0.
        let radius = 0.08_f32;
        let v = Vec3::new(0.0, 0.0, radius);
        let n = Vec3::Z;
        let (p_dqs, n_dqs) =
            skin_vertex_dual_quat(&dqs, [0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0], v, n, false);

        // Linear blend skinning collapses radial distance to r * cos(angle/2) = 0.08 * cos(40 deg).
        let m0 = Mat4::IDENTITY;
        let m1 = Mat4::from_quat(wrist_rot);
        let p_lbs = (m0 * 0.5 + m1 * 0.5).transform_point3(v);

        let dqs_radial = (p_dqs - pivot).length();
        let lbs_radial = (p_lbs - pivot).length();
        assert!(p_dqs.is_finite() && (n_dqs.length() - 1.0).abs() < 1e-5);
        assert!(
            dqs_radial >= radius * 0.98,
            "DQS radial distance {dqs_radial} collapsed below 98% of {radius}"
        );
        assert!(
            dqs_radial > lbs_radial + 0.015,
            "DQS ({dqs_radial}) should preserve volume vs LBS collapse ({lbs_radial})"
        );
    }

    #[test]
    fn test_hand_pose_preset_backward_compat() {
        // Legacy HeliodonState JSON lacking `asset.hand_pose`.
        let mut base = HeliodonState::default();
        base.asset.asset_id = "model1".to_string();
        let mut state_val = serde_json::to_value(&base).unwrap();
        state_val["asset"].as_object_mut().unwrap().remove("hand_pose");
        let legacy_state_json = serde_json::to_string(&state_val).unwrap();

        let parsed_state = HeliodonState::from_json_str(&legacy_state_json).unwrap();
        assert!(parsed_state.asset.hand_pose.anatomical_limits);
        assert!(!parsed_state.asset.hand_pose.mirror_left);
        assert_eq!(parsed_state.asset.hand_pose.curl, 0.0);

        // Legacy PresetFile JSON lacking `hand_pose`.
        let preset = PresetFile::from_state(
            "Legacy Studio",
            PresetCategory::Classic,
            PresetSourceApp::DesktopPc,
            &base,
        )
        .unwrap();
        let mut preset_val = serde_json::to_value(&preset).unwrap();
        preset_val.as_object_mut().unwrap().remove("hand_pose");
        let legacy_preset_json = serde_json::to_string(&preset_val).unwrap();

        let parsed_preset: PresetFile = serde_json::from_str(&legacy_preset_json).unwrap();
        parsed_preset.validate().unwrap();
        assert!(parsed_preset.hand_pose.is_none());

        let mut target_state = HeliodonState::default();
        apply_preset_to_state(&parsed_preset, &mut target_state, &[]).unwrap();
        assert!(target_state.asset.hand_pose.anatomical_limits);
    }

    #[test]
    fn test_hand_skinning_shadow_parity() {
        use crate::mesh::{FormMesh, FormVertex};
        use crate::pipeline::{FormCoreEngine, HeadlessConfig};
        use crate::uniforms::RIG_TIER_SKINNED_64;

        let skel = make_synthetic_hand_skeleton();
        let tt = TurntableDeg::default();

        // Build a skinned box-finger mesh weighted to index joints (7..=9) and wrist (1)
        // so posing the finger alters both forward shading and cast shadow on a ground plane.
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        let mut push_box = |cx: f32, cy: f32, cz: f32, half: f32, joint_idx: u32| {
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
                v.joint_indices = [joint_idx, 0, 0, 0];
                v.joint_weights = [1.0, 0.0, 0.0, 0.0];
                verts.push(v);
            }
            let tris: [u32; 36] = [
                0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 1, 2, 6, 1,
                6, 5, 3, 0, 4, 3, 4, 7,
            ];
            for t in tris {
                indices.push(base + t);
            }
        };
        push_box(0.0, -0.10, 0.0, 0.12, 1);
        push_box(0.24, 0.22, 0.05, 0.10, 9);

        let mut mesh = FormMesh::new("hand_right", verts, indices);
        mesh.rig_tier = RIG_TIER_SKINNED_64;

        let rest_pose = HandPoseState::default();
        let mut open_pose = HandPoseState::default();
        open_pose.apply_preset("open").unwrap();
        let mut fist_pose = HandPoseState::default();
        fist_pose.apply_preset("fist").unwrap();
        let mut left_open_pose = open_pose.clone();
        left_open_pose.mirror_left = true;

        let rest_eval = evaluate_hand_rig(&skel, &rest_pose, &tt);
        let open_eval = evaluate_hand_rig(&skel, &open_pose, &tt);
        let fist_eval = evaluate_hand_rig(&skel, &fist_pose, &tt);
        let left_eval = evaluate_hand_rig(&skel, &left_open_pose, &tt);

        // Verify posed vertex & shadow bounds shift deterministically with zero NaNs.
        let v_tip = Vec3::new(0.24, 0.22, 0.05);
        let n_tip = Vec3::Z;
        let (p_rest, _) = skin_vertex_dual_quat(
            &rest_eval.skinning.joint_dual_quats,
            [9, 0, 0, 0],
            [1.0, 0.0, 0.0, 0.0],
            v_tip,
            n_tip,
            false,
        );
        let (p_fist, _) = skin_vertex_dual_quat(
            &fist_eval.skinning.joint_dual_quats,
            [9, 0, 0, 0],
            [1.0, 0.0, 0.0, 0.0],
            v_tip,
            n_tip,
            false,
        );
        let (p_open, _) = skin_vertex_dual_quat(
            &open_eval.skinning.joint_dual_quats,
            [9, 0, 0, 0],
            [1.0, 0.0, 0.0, 0.0],
            v_tip,
            n_tip,
            false,
        );
        let (p_left, _) = skin_vertex_dual_quat(
            &left_eval.skinning.joint_dual_quats,
            [9, 0, 0, 0],
            [1.0, 0.0, 0.0, 0.0],
            v_tip,
            n_tip,
            true,
        );
        assert!(
            p_rest.is_finite() && p_fist.is_finite() && p_open.is_finite() && p_left.is_finite()
        );
        assert!((p_rest - p_fist).length() > 0.05);
        assert!(
            (p_open.x + p_left.x).abs() < 1e-4,
            "mirror_left should reflect X"
        );

        let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).unwrap();
        engine.set_mesh(&mesh).unwrap();

        let mut state = HeliodonState::default();
        state.asset.asset_id = "hand_right".to_string();
        state.asset.ground_plane_enabled = true;
        state.camera.pitch_deg = 22.0;
        state.camera.distance = 3.2;

        state.asset.hand_pose = rest_pose;
        let frame_rest = engine
            .render_full_to_rgba8(&state, Some(&rest_eval.skinning), None, 128, 128, 1.0, false)
            .unwrap();

        state.asset.hand_pose = fist_pose;
        let frame_fist = engine
            .render_full_to_rgba8(&state, Some(&fist_eval.skinning), None, 128, 128, 1.0, false)
            .unwrap();

        state.asset.hand_pose = open_pose;
        let frame_open = engine
            .render_full_to_rgba8(&state, Some(&open_eval.skinning), None, 128, 128, 1.0, false)
            .unwrap();

        state.asset.hand_pose = left_open_pose;
        let frame_left = engine
            .render_full_to_rgba8(&state, Some(&left_eval.skinning), None, 128, 128, 1.0, false)
            .unwrap();

        assert_ne!(
            frame_rest.rgba8, frame_fist.rgba8,
            "posed skinning must change rendered & shadow pixels"
        );
        assert_ne!(
            frame_open.rgba8, frame_left.rgba8,
            "mirrored left hand must render distinct silhouette"
        );
        assert!(frame_left.rgba8.iter().any(|&b| b > 40));
    }

    #[test]
    fn test_thumb_ik_converges_and_respects_limits() {
        let skel = make_synthetic_hand_skeleton();
        let tt = TurntableDeg::default();

        // Generate a known reachable target from a valid anatomical pose, then solve from rest.
        let mut goal_pose = HandPoseState::default();
        goal_pose.fingers[0].mcp_deg = 28.0;
        goal_pose.fingers[0].splay = -18.0;
        goal_pose.fingers[0].pip_deg = 24.0;
        goal_pose.fingers[0].dip_deg = 32.0;
        let (target_w, _) = eval_thumb_tip_and_cmc_world(&skel, &goal_pose, &tt).unwrap();

        let mut solved = HandPoseState::default();
        let err = solve_thumb_ik_world(&skel, &mut solved, &tt, target_w);
        assert!(err < 0.02, "thumb IK failed to converge: err={err}");
        assert!(solved.fingers[0].mcp_deg >= -15.0 && solved.fingers[0].mcp_deg <= 38.0);
        assert!(solved.fingers[0].splay >= -25.0 && solved.fingers[0].splay <= 25.0);
        assert!(solved.fingers[0].pip_deg >= -15.0 && solved.fingers[0].pip_deg <= 55.0);
        assert!(solved.fingers[0].dip_deg >= -15.0 && solved.fingers[0].dip_deg <= 70.0);

        // Unreachable target must stay finite and clamped within anatomical limits.
        let mut clamped = HandPoseState::default();
        let _ = solve_thumb_ik_world(&skel, &mut clamped, &tt, Vec3::new(-1.5, -1.5, 1.5));
        assert!(clamped.fingers[0].mcp_deg >= -15.0 && clamped.fingers[0].mcp_deg <= 38.0);
        assert!(clamped.fingers[0].splay >= -25.0 && clamped.fingers[0].splay <= 25.0);
        assert!(clamped.fingers[0].pip_deg >= -15.0 && clamped.fingers[0].pip_deg <= 55.0);
        assert!(clamped.fingers[0].dip_deg >= -15.0 && clamped.fingers[0].dip_deg <= 70.0);

        // Mirrored left hand must also converge cleanly on a mirrored target.
        let mut goal_left = goal_pose;
        goal_left.mirror_left = true;
        let (target_left_w, _) = eval_thumb_tip_and_cmc_world(&skel, &goal_left, &tt).unwrap();
        let mut solved_left = HandPoseState {
            mirror_left: true,
            ..Default::default()
        };
        let err_left = solve_thumb_ik_world(&skel, &mut solved_left, &tt, target_left_w);
        assert!(err_left < 0.02, "left-hand thumb IK failed: err={err_left}");
    }

    #[test]
    fn test_thumb_ik_screen_drag_and_pinch_snap() {
        let skel = make_synthetic_hand_skeleton();
        let mut state = HeliodonState::default();
        state.asset.asset_id = "hand_right".to_string();
        state.camera.distance = 2.0;

        let eval = evaluate_hand_rig(&skel, &state.asset.hand_pose, &state.asset.turntable_deg);
        let capsules = project_hand_finger_capsules(&eval, &state, 800.0, 600.0);
        let index_cap = capsules.iter().find(|c| c.finger == 1).unwrap();
        let index_tip_xy = *index_cap.points.last().unwrap();

        // Dragging onto index fingertip without Shift should snap to finger 1 (Index).
        let snap_info = solve_thumb_ik_screen_drag(
            &skel,
            &mut state,
            index_tip_xy[0],
            index_tip_xy[1],
            800.0,
            600.0,
            false,
            0.0,
            None,
        );
        assert_eq!(snap_info.snapped_finger, Some(1));
        assert!(snap_info.tip_view_depth > 0.1 && snap_info.tip_view_depth.is_finite());

        // Dragging with Shift held must NOT snap and must respond to depth_offset.
        let mut state_shift = HeliodonState::default();
        state_shift.asset.asset_id = "hand_right".to_string();
        state_shift.camera.distance = 2.0;
        let shift_info = solve_thumb_ik_screen_drag(
            &skel,
            &mut state_shift,
            index_tip_xy[0],
            index_tip_xy[1],
            800.0,
            600.0,
            true,
            0.12,
            Some(snap_info.tip_view_depth),
        );
        assert_eq!(shift_info.snapped_finger, None);
    }
}
