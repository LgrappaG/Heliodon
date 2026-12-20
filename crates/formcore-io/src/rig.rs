//! 2-tier rig mapper: manifest `bone_map` + Mixamo/Rigify/VRM heuristics -> 64-joint `SkinningUniforms`.

use std::collections::HashMap;

use formcore::hand_rig::HandJointId;
use formcore::state::{RigPoseDeg, TurntableDeg};
use formcore::uniforms::{
    DualQuat, SkinningUniforms, MAX_JOINTS, RIG_TIER_SKINNED_64, RIG_TIER_STATIC_TURNTABLE,
};
use glam::{EulerRot, Quat};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum RigRegion {
    Head = 0,
    Neck = 1,
    EyeL = 2,
    EyeR = 3,
    ShoulderL = 4,
    ShoulderR = 5,
}

impl RigRegion {
    pub fn manifest_key(self) -> &'static str {
        match self {
            Self::Head => "head",
            Self::Neck => "neck",
            Self::EyeL => "eye_l",
            Self::EyeR => "eye_r",
            Self::ShoulderL => "shoulder_l",
            Self::ShoulderR => "shoulder_r",
        }
    }

    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Head),
            1 => Some(Self::Neck),
            2 => Some(Self::EyeL),
            3 => Some(Self::EyeR),
            4 => Some(Self::ShoulderL),
            5 => Some(Self::ShoulderR),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RigBoneMap {
    pub joint_names: Vec<String>,
    pub region_to_joint: HashMap<RigRegion, usize>,
}

const ALL_REGIONS: [RigRegion; 6] = [
    RigRegion::Head,
    RigRegion::Neck,
    RigRegion::EyeL,
    RigRegion::EyeR,
    RigRegion::ShoulderL,
    RigRegion::ShoulderR,
];

fn default_aliases(region: RigRegion) -> &'static [&'static str] {
    match region {
        RigRegion::Head => &["head", "mixamorig:head", "def-spine.006", "j_bip_c_head", "bip01_head"],
        RigRegion::Neck => &["neck", "mixamorig:neck", "def-spine.004", "j_bip_c_neck", "bip01_neck"],
        RigRegion::EyeL => &["eye_l", "lefteye", "eye.l", "def-eye.l", "j_adj_l_faceeye"],
        RigRegion::EyeR => &["eye_r", "righteye", "eye.r", "def-eye.r", "j_adj_r_faceeye"],
        RigRegion::ShoulderL => &[
            "shoulder_l",
            "clavicle_l",
            "mixamorig:leftshoulder",
            "shoulder.l",
            "def-shoulder.l",
            "j_bip_l_shoulder",
        ],
        RigRegion::ShoulderR => &[
            "shoulder_r",
            "clavicle_r",
            "mixamorig:rightshoulder",
            "shoulder.r",
            "def-shoulder.r",
            "j_bip_r_shoulder",
        ],
    }
}

fn find_matching_joint(
    joint_names: &[String],
    candidates: &[String],
) -> Option<usize> {
    // Pass 1: exact case-insensitive match
    for cand in candidates {
        let cand_low = cand.to_ascii_lowercase();
        if let Some(idx) = joint_names
            .iter()
            .position(|j| j.to_ascii_lowercase() == cand_low)
        {
            return Some(idx);
        }
    }
    // Pass 2: suffix or token substring match (handles namespace prefixes like Armature|Head)
    for cand in candidates {
        let cand_low = cand.to_ascii_lowercase();
        if let Some(idx) = joint_names.iter().position(|j| {
            let jl = j.to_ascii_lowercase();
            jl.ends_with(&cand_low) || jl.contains(&cand_low)
        }) {
            return Some(idx);
        }
    }
    None
}

impl RigBoneMap {
    /// Builds a `RigBoneMap` from imported joint names (`<= 64`) and optional explicit
    /// manifest `bone_map` overrides.
    pub fn from_joints(
        joint_names: Vec<String>,
        manifest_map: Option<&HashMap<String, Vec<String>>>,
    ) -> Self {
        let capped_names: Vec<String> = joint_names.into_iter().take(MAX_JOINTS).collect();
        let mut region_to_joint = HashMap::new();

        for region in ALL_REGIONS {
            let mut candidates: Vec<String> = Vec::new();
            if let Some(map) = manifest_map {
                if let Some(explicit) = map.get(region.manifest_key()) {
                    candidates.extend(explicit.iter().cloned());
                }
            }
            for &alias in default_aliases(region) {
                candidates.push(alias.to_string());
            }

            if let Some(idx) = find_matching_joint(&capped_names, &candidates) {
                region_to_joint.insert(region, idx);
            }
        }

        Self {
            joint_names: capped_names,
            region_to_joint,
        }
    }

    pub fn is_skinned(&self) -> bool {
        !self.joint_names.is_empty() && !self.region_to_joint.is_empty()
    }
}

fn normalize_hand_joint_token(raw: &str) -> String {
    let stripped_ns = raw.rsplit([':', '|', '/']).next().unwrap_or(raw);
    let low = stripped_ns.to_ascii_lowercase();
    let no_prefix = low
        .strip_prefix("def-")
        .or_else(|| low.strip_prefix("def_"))
        .or_else(|| low.strip_prefix("org-"))
        .or_else(|| low.strip_prefix("org_"))
        .or_else(|| low.strip_prefix("mch-"))
        .or_else(|| low.strip_prefix("mch_"))
        .unwrap_or(&low);
    no_prefix.replace(['.', '-', ' '], "_")
}

/// Maps a glTF bone/joint name to a typed `HandJointId` using case-insensitive flexible matching.
/// When `has_thumb_01` is `false` (e.g. `palm_thumb`, `thumb_02`, `thumb_03`, `thumb_04`),
/// `thumb_02..04` shift cleanly onto `Thumb01..Thumb03`.
pub fn map_hand_joint_name(name: &str, has_thumb_01: bool) -> Option<HandJointId> {
    let tok = normalize_hand_joint_token(name);
    let trimmed = tok
        .strip_suffix("_r")
        .or_else(|| tok.strip_suffix("_l"))
        .unwrap_or(&tok);

    match trimmed {
        "forearm" | "lowerarm" | "lower_arm" => Some(HandJointId::Forearm),
        "wrist" | "hand" => Some(HandJointId::Wrist),
        "palm_thumb" | "thumb_metacarpal" | "metacarpal_thumb" | "thumb_00" => {
            Some(HandJointId::PalmThumb)
        }
        "palm_index" | "index_metacarpal" | "metacarpal_index" | "index_00" => {
            Some(HandJointId::PalmIndex)
        }
        "palm_middle" | "middle_metacarpal" | "metacarpal_middle" | "middle_00" => {
            Some(HandJointId::PalmMiddle)
        }
        "palm_ring" | "ring_metacarpal" | "metacarpal_ring" | "ring_00" => {
            Some(HandJointId::PalmRing)
        }
        "palm_pinky" | "palm_little" | "pinky_metacarpal" | "little_metacarpal" | "pinky_00" => {
            Some(HandJointId::PalmPinky)
        }
        "thumb_01" | "thumb1" | "thumb_proximal" => Some(HandJointId::Thumb01),
        "thumb_02" | "thumb2" | "thumb_intermediate" => Some(if has_thumb_01 {
            HandJointId::Thumb02
        } else {
            HandJointId::Thumb01
        }),
        "thumb_03" | "thumb3" | "thumb_distal" => Some(if has_thumb_01 {
            HandJointId::Thumb03
        } else {
            HandJointId::Thumb02
        }),
        "thumb_04" | "thumb4" => {
            if has_thumb_01 {
                None
            } else {
                Some(HandJointId::Thumb03)
            }
        }
        "index_01" | "index1" | "index_proximal" => Some(HandJointId::Index01),
        "index_02" | "index2" | "index_intermediate" => Some(HandJointId::Index02),
        "index_03" | "index3" | "index_distal" => Some(HandJointId::Index03),
        "middle_01" | "middle1" | "middle_proximal" => Some(HandJointId::Middle01),
        "middle_02" | "middle2" | "middle_intermediate" => Some(HandJointId::Middle02),
        "middle_03" | "middle3" | "middle_distal" => Some(HandJointId::Middle03),
        "ring_01" | "ring1" | "ring_proximal" => Some(HandJointId::Ring01),
        "ring_02" | "ring2" | "ring_intermediate" => Some(HandJointId::Ring02),
        "ring_03" | "ring3" | "ring_distal" => Some(HandJointId::Ring03),
        "pinky_01" | "pinky1" | "little_01" | "little1" | "pinky_proximal" => {
            Some(HandJointId::Pinky01)
        }
        "pinky_02" | "pinky2" | "little_02" | "little2" | "pinky_intermediate" => {
            Some(HandJointId::Pinky02)
        }
        "pinky_03" | "pinky3" | "little_03" | "little3" | "pinky_distal" => {
            Some(HandJointId::Pinky03)
        }
        _ => None,
    }
}

/// Returns `true` when joint names predominantly map to an articulated hand armature.
pub fn is_hand_joint_set(joint_names: &[String]) -> bool {
    let has_thumb_01 = joint_names.iter().any(|n| {
        let t = normalize_hand_joint_token(n);
        matches!(t.as_str(), "thumb_01" | "thumb1" | "thumb_proximal")
    });
    let mapped = joint_names
        .iter()
        .filter(|n| map_hand_joint_name(n, has_thumb_01).is_some())
        .count();
    mapped >= 10
}

/// Builds `SkinningUniforms` combining global model turntable rotation and per-region 3-DOF
/// pose offsets for skinned rigs.
pub fn build_skinned_matrices(
    rig_map: Option<&RigBoneMap>,
    pose: &RigPoseDeg,
    turntable: &TurntableDeg,
) -> SkinningUniforms {
    let mut out = SkinningUniforms::default();
    let root_q = Quat::from_euler(
        EulerRot::YXZ,
        turntable.yaw.to_radians(),
        turntable.pitch.to_radians(),
        turntable.roll.to_radians(),
    )
    .normalize();
    let root_dq = DualQuat::from_rotation_translation(root_q.to_array(), [0.0, 0.0, 0.0]);

    let Some(map) = rig_map.filter(|m| m.is_skinned()) else {
        out.joint_dual_quats[0] = root_dq;
        out.skin_meta = [1, RIG_TIER_STATIC_TURNTABLE, 0, 0];
        return out;
    };

    let joint_count = map.joint_names.len().min(MAX_JOINTS);
    for dq in out.joint_dual_quats.iter_mut().take(joint_count) {
        *dq = root_dq;
    }

    let region_pose = [
        (RigRegion::Head, pose.head),
        (RigRegion::Neck, pose.neck),
        (RigRegion::EyeL, pose.eye_l),
        (RigRegion::EyeR, pose.eye_r),
        (RigRegion::ShoulderL, pose.shoulder_l),
        (RigRegion::ShoulderR, pose.shoulder_r),
    ];

    for (region, e) in region_pose {
        if let Some(&idx) = map.region_to_joint.get(&region) {
            if idx < MAX_JOINTS {
                let local_q = Quat::from_euler(
                    EulerRot::YXZ,
                    e.yaw.to_radians(),
                    e.pitch.to_radians(),
                    e.roll.to_radians(),
                );
                let combined_q = (root_q * local_q).normalize();
                out.joint_dual_quats[idx] =
                    DualQuat::from_rotation_translation(combined_q.to_array(), [0.0, 0.0, 0.0]);
            }
        }
    }

    out.skin_meta = [joint_count as u32, RIG_TIER_SKINNED_64, 0, 0];
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_mixamo_and_rigify_bones_and_builds_skinned_uniforms() {
        let joints = vec![
            "mixamorig:Hips".to_string(),
            "mixamorig:Neck".to_string(),
            "mixamorig:Head".to_string(),
            "LeftEye".to_string(),
            "RightEye".to_string(),
            "DEF-shoulder.L".to_string(),
            "DEF-shoulder.R".to_string(),
        ];
        let map = RigBoneMap::from_joints(joints, None);
        assert!(map.is_skinned());
        assert_eq!(map.region_to_joint.get(&RigRegion::Head), Some(&2));
        assert_eq!(map.region_to_joint.get(&RigRegion::Neck), Some(&1));
        assert_eq!(map.region_to_joint.get(&RigRegion::EyeL), Some(&3));
        assert_eq!(map.region_to_joint.get(&RigRegion::EyeR), Some(&4));
        assert_eq!(map.region_to_joint.get(&RigRegion::ShoulderL), Some(&5));
        assert_eq!(map.region_to_joint.get(&RigRegion::ShoulderR), Some(&6));

        let mut pose = RigPoseDeg::default();
        pose.head.yaw = 25.0;
        let uniforms = build_skinned_matrices(Some(&map), &pose, &TurntableDeg::default());
        assert_eq!(uniforms.skin_meta[1], RIG_TIER_SKINNED_64);
        assert_ne!(uniforms.joint_dual_quats[2], uniforms.joint_dual_quats[0]);
    }
}
