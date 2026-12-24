//! Atomic cross-app preset library and opt-in `session.json` sync (`contracts/preset_schema.json`).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::hand_rig::HandPoseState;
use crate::state::{
    is_valid_logical_asset_id, CameraState, HeliodonState, LightingState, MaterialState,
    SceneSlotState, SourceApp, StateError, ValueStudyState, MAX_SCENE_SLOTS,
};
pub use crate::state::resolve_asset_id_with_fallback;

const MAX_CUSTOM_HAND_POSE_JSON_BYTES: usize = 64 * 1024;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug)]
pub enum StorageError {
    Io(std::io::Error),
    Json(serde_json::Error),
    State(StateError),
    Validation(String),
    NotFound(String),
}

impl core::fmt::Display for StorageError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "storage I/O error: {e}"),
            Self::Json(e) => write!(f, "storage JSON error: {e}"),
            Self::State(e) => write!(f, "{e}"),
            Self::Validation(m) => write!(f, "preset validation error: {m}"),
            Self::NotFound(id) => write!(f, "preset '{id}' not found"),
        }
    }
}

impl std::error::Error for StorageError {}

impl From<std::io::Error> for StorageError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for StorageError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

impl From<StateError> for StorageError {
    fn from(e: StateError) -> Self {
        Self::State(e)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetCategory {
    Classic,
    Portrait,
    Dramatic,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetSourceApp {
    DesktopPc,
    KritaDocker,
    Android,
    Builtin,
}

impl From<SourceApp> for PresetSourceApp {
    fn from(app: SourceApp) -> Self {
        match app {
            SourceApp::DesktopPc => Self::DesktopPc,
            SourceApp::KritaDocker => Self::KritaDocker,
            SourceApp::Android => Self::Android,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetFile {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub category: PresetCategory,
    pub builtin: bool,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub source_app: PresetSourceApp,
    pub asset_id: String,
    pub lighting: LightingState,
    pub material: MaterialState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<CameraState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_study: Option<ValueStudyState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand_pose: Option<HandPoseState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_slots: Option<Vec<SceneSlotState>>,
}

impl PresetFile {
    pub fn from_state(
        name: impl Into<String>,
        category: PresetCategory,
        source_app: PresetSourceApp,
        state: &HeliodonState,
    ) -> Result<Self, StorageError> {
        state.validate()?;
        let now = now_epoch_ms();
        let clean_name = name.into();
        let trimmed = clean_name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 64 {
            return Err(StorageError::Validation(
                "preset name must be 1..=64 characters".into(),
            ));
        }
        let preset = Self {
            schema_version: 1,
            id: Uuid::new_v4().to_string(),
            name: trimmed.to_string(),
            category,
            builtin: false,
            created_at_ms: now,
            updated_at_ms: now,
            source_app,
            asset_id: state.asset.asset_id.clone(),
            lighting: state.lighting.clone(),
            material: state.material.clone(),
            camera: Some(state.camera.clone()),
            value_study: Some(state.value_study.clone()),
            hand_pose: if state.asset.asset_id == "hand_right"
                || state
                    .scene_slots
                    .iter()
                    .any(|s| s.enabled && s.asset_id == "hand_right")
            {
                Some(state.asset.hand_pose.clone())
            } else {
                None
            },
            scene_slots: if state.scene_slots.is_empty() {
                None
            } else {
                Some(state.scene_slots.clone())
            },
        };
        preset.validate()?;
        Ok(preset)
    }

    pub fn validate(&self) -> Result<(), StorageError> {
        if self.schema_version != 1 {
            return Err(StorageError::Validation(format!(
                "preset schema_version must be 1, got {}",
                self.schema_version
            )));
        }
        if Uuid::parse_str(&self.id).is_err() {
            return Err(StorageError::Validation(format!(
                "preset id must be a UUID, got '{}'",
                self.id
            )));
        }
        let len = self.name.chars().count();
        if self.name.trim().is_empty() || len > 64 {
            return Err(StorageError::Validation(
                "preset name must be 1..=64 characters".into(),
            ));
        }
        if self.asset_id.trim().is_empty() {
            return Err(StorageError::Validation("asset_id cannot be empty".into()));
        }

        if !is_valid_logical_asset_id(&self.asset_id) {
            return Err(StorageError::Validation(format!(
                "preset asset_id must match [A-Za-z0-9_-]{{1,128}}, got '{}'",
                self.asset_id
            )));
        }

        self.lighting.validate()?;
        self.material.validate()?;
        if let Some(ref cam) = self.camera {
            cam.validate()?;
        }
        if let Some(ref vs) = self.value_study {
            vs.validate()?;
        }
        if let Some(ref hp) = self.hand_pose {
            hp.validate()?;
        }
        if let Some(ref slots) = self.scene_slots {
            if slots.len() > MAX_SCENE_SLOTS {
                return Err(StorageError::Validation(format!(
                    "preset scene_slots length must be <= {MAX_SCENE_SLOTS}"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetBundle {
    pub schema_version: u32,
    pub bundle_type: String,
    pub exported_at_ms: u64,
    pub presets: Vec<PresetFile>,
}

impl PresetBundle {
    pub fn validate(&self) -> Result<(), StorageError> {
        if self.schema_version != 1 {
            return Err(StorageError::Validation(
                "bundle schema_version must be 1".into(),
            ));
        }
        if self.bundle_type != "heliodon_preset_bundle" {
            return Err(StorageError::Validation(format!(
                "bundle_type must be 'heliodon_preset_bundle', got '{}'",
                self.bundle_type
            )));
        }
        if self.presets.is_empty() {
            return Err(StorageError::Validation(
                "preset bundle must contain at least 1 preset".into(),
            ));
        }
        for p in &self.presets {
            p.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PresetOrBundle {
    Single(Box<PresetFile>),
    Bundle(PresetBundle),
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Returns `%APPDATA%\Heliodon` on Windows, or `.heliodon` fallback on other platforms.
pub fn default_heliodon_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("Heliodon");
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join(".heliodon");
            }
        }
    }
    PathBuf::from(".heliodon")
}

/// Writes UTF-8 payload atomically using `<target>.tmp.<pid>.<seq>`, `sync_all()`, and `fs::rename`.
pub fn write_atomic_json(target: &Path, payload: &str) -> Result<(), StorageError> {
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("payload.json");
    let tmp_path = target.with_file_name(format!("{file_name}.tmp.{pid}.{seq}"));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp_path)?;
        f.write_all(payload.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(StorageError::Io(err));
    }

    let mut delay_ms = 2_u64;
    for attempt in 0..8_u32 {
        match fs::rename(&tmp_path, target) {
            Ok(()) => return Ok(()),
            Err(err)
                if err.kind() == std::io::ErrorKind::PermissionDenied && attempt < 7 =>
            {
                thread::sleep(Duration::from_millis(delay_ms));
                delay_ms = (delay_ms * 2).min(30);
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp_path);
                return Err(StorageError::Io(err));
            }
        }
    }
    let _ = fs::remove_file(&tmp_path);
    Err(StorageError::Io(std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        "atomic rename exhausted retries",
    )))
}

#[derive(Debug, Clone)]
pub struct PresetStore {
    root_dir: PathBuf,
}

impl PresetStore {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: data_dir.into(),
        }
    }

    pub fn presets_dir(&self) -> PathBuf {
        self.root_dir.join("presets")
    }

    fn preset_path(&self, preset_id: &str) -> Result<PathBuf, StorageError> {
        let parsed = Uuid::parse_str(preset_id).map_err(|_| {
            StorageError::Validation(format!("preset_id must be a valid UUID, got '{preset_id}'"))
        })?;
        Ok(self.presets_dir().join(format!("{parsed}.json")))
    }

    pub fn save_atomic(&self, preset: &PresetFile) -> Result<PathBuf, StorageError> {
        preset.validate()?;
        let path = self.preset_path(&preset.id)?;
        let json = serde_json::to_string_pretty(preset)?;
        write_atomic_json(&path, &json)?;
        Ok(path)
    }

    pub fn load(&self, preset_id: &str) -> Result<PresetFile, StorageError> {
        let path = self.preset_path(preset_id)?;
        if !path.exists() {
            return Err(StorageError::NotFound(preset_id.to_string()));
        }
        let text = fs::read_to_string(&path)?;
        let preset: PresetFile = serde_json::from_str(&text)?;
        preset.validate()?;
        Ok(preset)
    }

    pub fn delete(&self, preset_id: &str) -> Result<(), StorageError> {
        let path = self.preset_path(preset_id)?;
        if !path.exists() {
            return Err(StorageError::NotFound(preset_id.to_string()));
        }
        fs::remove_file(path)?;
        Ok(())
    }

    pub fn list_presets(&self) -> Result<Vec<PresetFile>, StorageError> {
        let dir = self.presets_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            let is_json = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
            if !is_json || !path.is_file() {
                continue;
            }
            if let Ok(text) = fs::read_to_string(&path) {
                if let Ok(preset) = serde_json::from_str::<PresetFile>(&text) {
                    if preset.validate().is_ok() {
                        out.push(preset);
                    }
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        Ok(out)
    }

    pub fn export_bundle(&self, preset_ids: &[String]) -> Result<String, StorageError> {
        let mut presets = Vec::new();
        if preset_ids.is_empty() {
            presets = self.list_presets()?;
        } else {
            for id in preset_ids {
                presets.push(self.load(id)?);
            }
        }
        let bundle = PresetBundle {
            schema_version: 1,
            bundle_type: "heliodon_preset_bundle".to_string(),
            exported_at_ms: now_epoch_ms(),
            presets,
        };
        bundle.validate()?;
        Ok(serde_json::to_string_pretty(&bundle)?)
    }

    pub fn import_json(&self, json: &str) -> Result<Vec<PresetFile>, StorageError> {
        let parsed: PresetOrBundle = serde_json::from_str(json)?;
        let items = match parsed {
            PresetOrBundle::Single(p) => {
                p.validate()?;
                vec![*p]
            }
            PresetOrBundle::Bundle(b) => {
                b.validate()?;
                b.presets
            }
        };
        for item in &items {
            self.save_atomic(item)?;
        }
        Ok(items)
    }
}

/// Applies a `PresetFile` onto a `HeliodonState` using logical `asset_id` fallback if needed.
pub fn apply_preset_to_state(
    preset: &PresetFile,
    state: &mut HeliodonState,
    available_user_assets: &[String],
) -> Result<(), StorageError> {
    preset.validate()?;
    state.asset.asset_id =
        resolve_asset_id_with_fallback(&preset.asset_id, available_user_assets);
    state.lighting = preset.lighting.clone();
    state.material = preset.material.clone();
    if let Some(ref cam) = preset.camera {
        state.camera = cam.clone();
    }
    if let Some(ref vs) = preset.value_study {
        state.value_study = vs.clone();
    }
    if let Some(ref hp) = preset.hand_pose {
        state.asset.hand_pose = hp.clone();
    }
    if let Some(ref slots) = preset.scene_slots {
        let mut resolved_slots = slots.clone();
        for s in &mut resolved_slots {
            if s.enabled && !s.asset_id.is_empty() {
                s.asset_id = resolve_asset_id_with_fallback(&s.asset_id, available_user_assets);
            }
        }
        state.scene_slots = resolved_slots;
        state.sync_slot0_to_legacy_asset();
    } else {
        state.scene_slots.clear();
    }
    Ok(())
}

fn validate_hand_pose_name(raw: &str) -> Result<String, StorageError> {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count == 0 || count > 80 {
        return Err(StorageError::Validation(
            "hand pose name must be 1..=80 characters".into(),
        ));
    }
    if trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.chars().any(|c| c.is_control())
    {
        return Err(StorageError::Validation(
            "hand pose name contains forbidden path or control characters".into(),
        ));
    }
    Ok(trimmed.to_string())
}

fn is_safe_pose_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.contains("..")
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomHandPoseFile {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub pose: HandPoseState,
}

impl CustomHandPoseFile {
    pub fn validate(&self) -> Result<(), StorageError> {
        if self.schema_version != 1 {
            return Err(StorageError::Validation(format!(
                "hand pose schema_version must be 1, got {}",
                self.schema_version
            )));
        }
        if !is_safe_pose_id(&self.id) {
            return Err(StorageError::Validation(format!(
                "invalid hand pose id '{}'",
                self.id
            )));
        }
        let _ = validate_hand_pose_name(&self.name)?;
        self.pose.validate()?;
        Ok(())
    }
}

/// Atomic custom hand pose store rooted at `<data_dir>/hand_poses/`.
#[derive(Debug, Clone)]
pub struct HandPoseStore {
    root_dir: PathBuf,
}

impl HandPoseStore {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: data_dir.into(),
        }
    }

    pub fn hand_poses_dir(&self) -> PathBuf {
        self.root_dir.join("hand_poses")
    }

    fn pose_path(&self, id: &str) -> Result<PathBuf, StorageError> {
        if !is_safe_pose_id(id) {
            return Err(StorageError::Validation(format!(
                "invalid hand pose id '{id}'"
            )));
        }
        Ok(self.hand_poses_dir().join(format!("{id}.json")))
    }

    pub fn save_atomic(
        &self,
        name: &str,
        pose: &HandPoseState,
    ) -> Result<CustomHandPoseFile, StorageError> {
        let clean_name = validate_hand_pose_name(name)?;
        pose.validate()?;
        let now = now_epoch_ms();
        let entry = CustomHandPoseFile {
            schema_version: 1,
            id: Uuid::new_v4().to_string(),
            name: clean_name,
            created_at_ms: now,
            updated_at_ms: now,
            pose: pose.clone(),
        };
        entry.validate()?;
        let json = serde_json::to_string_pretty(&entry)?;
        if json.len() > MAX_CUSTOM_HAND_POSE_JSON_BYTES {
            return Err(StorageError::Validation(format!(
                "hand pose JSON size {} exceeds {} byte limit",
                json.len(),
                MAX_CUSTOM_HAND_POSE_JSON_BYTES
            )));
        }
        let path = self.pose_path(&entry.id)?;
        write_atomic_json(&path, &json)?;
        Ok(entry)
    }

    pub fn load(&self, id: &str) -> Result<CustomHandPoseFile, StorageError> {
        let path = self.pose_path(id)?;
        if !path.exists() {
            return Err(StorageError::NotFound(id.to_string()));
        }
        let text = fs::read_to_string(&path)?;
        if text.len() > MAX_CUSTOM_HAND_POSE_JSON_BYTES {
            return Err(StorageError::Validation(
                "hand pose file exceeds 64 KB size limit".into(),
            ));
        }
        let entry: CustomHandPoseFile = serde_json::from_str(&text)?;
        entry.validate()?;
        Ok(entry)
    }

    pub fn delete(&self, id: &str) -> Result<(), StorageError> {
        let path = self.pose_path(id)?;
        if !path.exists() {
            return Err(StorageError::NotFound(id.to_string()));
        }
        fs::remove_file(path)?;
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<CustomHandPoseFile>, StorageError> {
        let dir = self.hand_poses_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            let is_json = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
            if !is_json || !path.is_file() {
                continue;
            }
            if let Ok(meta) = fs::metadata(&path) {
                if meta.len() > MAX_CUSTOM_HAND_POSE_JSON_BYTES as u64 {
                    continue;
                }
            }
            if let Ok(text) = fs::read_to_string(&path) {
                if let Ok(pose_file) = serde_json::from_str::<CustomHandPoseFile>(&text) {
                    if pose_file.validate().is_ok() {
                        out.push(pose_file);
                    }
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        Ok(out)
    }
}

/// Loop-free opt-in live session sync backed by `<data_dir>/session.json`.
#[derive(Debug, Clone)]
pub struct SessionSync {
    session_path: PathBuf,
    current_app: SourceApp,
    last_seen_revision: u64,
    last_seen_session_id: Option<String>,
    last_seen_meta: Option<(Option<SystemTime>, u64)>,
}

impl SessionSync {
    pub fn new(data_dir: impl Into<PathBuf>, current_app: SourceApp) -> Self {
        Self {
            session_path: data_dir.into().join("session.json"),
            current_app,
            last_seen_revision: 0,
            last_seen_session_id: None,
            last_seen_meta: None,
        }
    }

    pub fn session_path(&self) -> &Path {
        &self.session_path
    }

    pub fn last_seen_revision(&self) -> u64 {
        self.last_seen_revision
    }

    pub fn write_state(&mut self, state: &mut HeliodonState) -> Result<(), StorageError> {
        state.validate()?;
        let next_rev = state
            .sync_meta
            .revision
            .max(self.last_seen_revision)
            .saturating_add(1);
        state.sync_meta.revision = next_rev;
        state.sync_meta.updated_at_ms = now_epoch_ms();
        state.sync_meta.source_app = self.current_app;
        let json = state.to_json_string()?;
        write_atomic_json(&self.session_path, &json)?;
        if let Ok(m) = fs::metadata(&self.session_path) {
            self.last_seen_meta = Some((m.modified().ok(), m.len()));
        }
        self.last_seen_revision = next_rev;
        self.last_seen_session_id = Some(state.sync_meta.session_id.clone());
        Ok(())
    }

    /// Reads `session.json` and returns `Some(state)` ONLY if `source_app != self.current_app`
    /// and either `revision` increased or the peer restarted with a new `session_id`
    /// (eliminating PC <-> Krita feedback loops while tolerating peer restarts).
    pub fn poll_if_newer(&mut self) -> Result<Option<HeliodonState>, StorageError> {
        let meta = match fs::metadata(&self.session_path) {
            Ok(m) => (m.modified().ok(), m.len()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(StorageError::Io(e)),
        };
        if self.last_seen_meta.as_ref() == Some(&meta)
            && meta
                .0
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|d| d >= Duration::from_millis(50))
        {
            return Ok(None);
        }
        let text = match fs::read_to_string(&self.session_path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(StorageError::Io(e)),
        };
        self.last_seen_meta = Some(meta);
        let state = HeliodonState::from_json_str(&text)?;
        if state.sync_meta.source_app == self.current_app {
            return Ok(None);
        }
        let peer_restarted = self
            .last_seen_session_id
            .as_deref()
            .is_some_and(|prev| prev != state.sync_meta.session_id);
        if !peer_restarted && state.sync_meta.revision <= self.last_seen_revision {
            return Ok(None);
        }
        self.last_seen_revision = state.sync_meta.revision;
        self.last_seen_session_id = Some(state.sync_meta.session_id.clone());
        Ok(Some(state))
    }
}

/// Ensures unique per-test temporary directories without extra crate deps.
#[cfg(test)]
fn temp_test_dir(tag: &str) -> PathBuf {
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "heliodon_test_{tag}_{}_{}",
        std::process::id(),
        seq
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_preset_atomic_roundtrip_and_fallback() {
        let root = temp_test_dir("preset_atomic");
        let store = PresetStore::new(&root);

        let mut base_state = HeliodonState::default();
        base_state.asset.asset_id = "asaro_head".to_string();
        let preset = PresetFile::from_state(
            "Studio Rembrandt",
            PresetCategory::Classic,
            PresetSourceApp::DesktopPc,
            &base_state,
        )
        .unwrap();
        let target_id = preset.id.clone();

        // Concurrent atomic writes and reads across 4 threads.
        thread::scope(|s| {
            for t in 0..4_u32 {
                let st = &store;
                let mut p = preset.clone();
                p.lighting.exposure_ev = (t as f32 - 1.5) * 0.5;
                s.spawn(move || {
                    for iter in 0..10_u32 {
                        let mut p_iter = p.clone();
                        p_iter.updated_at_ms += iter as u64;
                        st.save_atomic(&p_iter).unwrap();
                        let loaded = st.load(&p_iter.id).unwrap();
                        assert_eq!(loaded.id, p_iter.id);
                    }
                });
            }
        });

        let list = store.list_presets().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, target_id);

        // Bundle export & re-import round-trip.
        let bundle_json = store.export_bundle(std::slice::from_ref(&target_id)).unwrap();
        let imported = store.import_json(&bundle_json).unwrap();
        assert_eq!(imported.len(), 1);

        // Logical asset_id fallback when user bust is absent vs present.
        let mut applied = HeliodonState::default();
        apply_preset_to_state(&imported[0], &mut applied, &[]).unwrap();
        assert_eq!(applied.asset.asset_id, "proc_planar_head");

        apply_preset_to_state(&imported[0], &mut applied, &["asaro_head".to_string()]).unwrap();
        assert_eq!(applied.asset.asset_id, "asaro_head");

        assert_eq!(
            resolve_asset_id_with_fallback("custom_missing_bust", &[]),
            "proc_sphere"
        );

        // Legacy v1 preset JSON (without new optional Wave 1 fields) must deserialize & validate cleanly.
        let legacy_v1_json = serde_json::json!({
            "schema_version": 1,
            "id": target_id,
            "name": "Legacy v1 Rembrandt",
            "category": "classic",
            "builtin": false,
            "created_at_ms": 1700000000000_u64,
            "updated_at_ms": 1700000000000_u64,
            "source_app": "desktop_pc",
            "asset_id": "proc_sphere",
            "lighting": {
                "exposure_ev": 0.0,
                "active_preset_id": "classic_rembrandt",
                "hdri": { "source": "north_light", "custom_path": null, "rotation_deg": 0.0, "intensity": 0.5 },
                "lights": [{
                    "id": "key_1", "kind": "key", "azimuth_deg": 45.0, "elevation_deg": 42.0,
                    "distance": 2.5, "intensity": 2.4, "kelvin": 5200, "tint_rgb": [1.0, 1.0, 1.0],
                    "area_size": [1.2, 1.2], "enabled": true, "muted": false, "solo": false, "casts_shadow": true
                }]
            },
            "material": {
                "preset": "matte_clay", "albedo_srgb": "#C4B9AD", "roughness": 0.88,
                "metallic": 0.0, "sss_weight": 0.0, "fresnel_rim_weight": 0.0
            }
        }).to_string();
        let legacy_imported = store.import_json(&legacy_v1_json).unwrap();
        assert_eq!(legacy_imported.len(), 1);
        assert!(!legacy_imported[0].material.planar_shading);
        assert!(!legacy_imported[0].lighting.hemisphere.enabled);

        // Delete works cleanly.
        store.delete(&target_id).unwrap();
        assert!(matches!(store.load(&target_id), Err(StorageError::NotFound(_))));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_session_sync_prevents_echo_loops() {
        let root = temp_test_dir("session_sync");
        let mut pc = SessionSync::new(&root, SourceApp::DesktopPc);
        let mut krita = SessionSync::new(&root, SourceApp::KritaDocker);

        let mut pc_state = HeliodonState::default();
        pc_state.lighting.exposure_ev = 1.25;
        pc.write_state(&mut pc_state).unwrap();

        // PC must ignore its own write.
        assert!(pc.poll_if_newer().unwrap().is_none());

        // Krita receives rev 1 once, then ignores duplicate polls.
        let from_pc = krita.poll_if_newer().unwrap().expect("krita sees pc rev 1");
        assert!((from_pc.lighting.exposure_ev - 1.25).abs() < 1e-5);
        assert!(krita.poll_if_newer().unwrap().is_none());

        // Krita writes rev 2; PC picks it up once.
        let mut krita_state = from_pc;
        krita_state.lighting.exposure_ev = -0.75;
        krita.write_state(&mut krita_state).unwrap();
        let from_krita = pc.poll_if_newer().unwrap().expect("pc sees krita rev 2");
        assert!((from_krita.lighting.exposure_ev + 0.75).abs() < 1e-5);
        assert!(pc.poll_if_newer().unwrap().is_none());

        let _ = fs::remove_dir_all(&root);
    }
}
