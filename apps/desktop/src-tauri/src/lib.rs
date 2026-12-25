//! Heliodon Studio Tauri v2 backend — non-blocking typed IPC around `formcore` + `formcore-io`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static TMP_UPLOAD_SEQ: AtomicU64 = AtomicU64::new(1);

use formcore::hand_rig::{
    evaluate_hand_rig, project_hand_finger_capsules, solve_thumb_ik_screen_drag, HandEvalOutput,
    HandFinger, HandPoseState, HandRigSkeleton, ProjectedFingerCapsule,
};
use formcore::procedural::generate_procedural;
use formcore::state::{
    is_valid_logical_asset_id, sanitize_asset_id, spherical_to_dir, SourceApp, TurntableDeg,
};
use formcore::storage::{
    default_heliodon_data_dir, CustomHandPoseFile, HandPoseStore, PresetCategory, PresetFile,
    PresetSourceApp, PresetStore, SessionSync,
};
use formcore::uniforms::{GizmoUniforms, SkinningUniforms};
use formcore::{
    analyze_ref_photo_lighting_and_value, build_gobo_mip_chain_from_png,
    build_matcap_mip_chain_from_png, downscale_rgba8_max_dim, encode_rgba8_png_with_state,
    estimate_key_direction_from_pins, parse_png_heliodon_state_with_fallback,
    pick_scene_slot as pick_scene_slot_core, prepare_ref_photo_rgba8, CpuTextureMipChain,
    FormCoreEngine, FormMesh, GizmoController, HeadlessConfig, HeliodonState, RefLightAnalysis,
    StateController, SurfaceTargetProfile, MAX_SCENE_SLOTS,
};
use formcore_io::{
    build_skinned_matrices, import_mesh_from_file_with_budget, load_asset_from_manifest,
    load_builtin_shared, load_radiance_hdr, AssetManifest, MeshOptimizationBudget,
    MeshOptimizationReport, RigBoneMap,
};
use serde::Serialize;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Emitter};

const MAX_RENDER_DIM: u32 = 4096;
const DEFAULT_SHADOW_MAP_SIZE: u32 = 2048;
const MAX_IMPORT_MESH_BYTES: u64 = 256 * 1024 * 1024;
const MAX_IPC_UPLOAD_BYTES: usize = 64 * 1024 * 1024;
const MAX_PNG_TEXTURE_BYTES: usize = 32 * 1024 * 1024;

#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::c_void;
    use std::ptr;

    const GMEM_MOVEABLE: u32 = 0x0002;
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_LAYERED: isize = 0x0008_0000;
    const LWA_ALPHA: u32 = 0x0000_0002;
    const FILE_NOTIFY_CHANGE_FILE_NAME: u32 = 0x0000_0001;
    const FILE_NOTIFY_CHANGE_SIZE: u32 = 0x0000_0008;
    const FILE_NOTIFY_CHANGE_LAST_WRITE: u32 = 0x0000_0010;
    const WAIT_OBJECT_0: u32 = 0x0000_0000;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClipboardFormatW(lpszFormat: *const u16) -> u32;
        fn OpenClipboard(hWndNewOwner: *mut c_void) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(uFormat: u32, hMem: *mut c_void) -> *mut c_void;
        fn CloseClipboard() -> i32;
        fn GetWindowLongPtrW(hWnd: *mut c_void, nIndex: i32) -> isize;
        fn SetWindowLongPtrW(hWnd: *mut c_void, nIndex: i32, dwNewLong: isize) -> isize;
        fn SetLayeredWindowAttributes(
            hwnd: *mut c_void,
            crKey: u32,
            bAlpha: u8,
            dwFlags: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> *mut c_void;
        fn GlobalLock(hMem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(hMem: *mut c_void) -> i32;
        fn GlobalFree(hMem: *mut c_void) -> *mut c_void;
        fn GetCurrentProcess() -> *mut c_void;
        fn SetProcessWorkingSetSizeEx(
            hProcess: *mut c_void,
            dwMinimumWorkingSetSize: usize,
            dwMaximumWorkingSetSize: usize,
            Flags: u32,
        ) -> i32;
        fn FindFirstChangeNotificationW(
            lpPathName: *const u16,
            bWatchSubtree: i32,
            dwNotifyFilter: u32,
        ) -> *mut c_void;
        fn FindNextChangeNotification(hChangeHandle: *mut c_void) -> i32;
        fn FindCloseChangeNotification(hChangeHandle: *mut c_void) -> i32;
        fn WaitForSingleObject(hHandle: *mut c_void, dwMilliseconds: u32) -> u32;
    }

    pub struct DirectoryChangeWatcher {
        handle: *mut c_void,
    }

    // SAFETY: Win32 directory change notification handle is thread-safe to transfer & wait on one watcher thread.
    unsafe impl Send for DirectoryChangeWatcher {}

    impl DirectoryChangeWatcher {
        pub fn new(dir: &std::path::Path) -> Option<Self> {
            use std::os::windows::ffi::OsStrExt;
            let _ = std::fs::create_dir_all(dir);
            let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
            wide.push(0);
            let mask = FILE_NOTIFY_CHANGE_FILE_NAME
                | FILE_NOTIFY_CHANGE_SIZE
                | FILE_NOTIFY_CHANGE_LAST_WRITE;
            // SAFETY: `wide` is NUL-terminated UTF-16 path.
            let handle = unsafe { FindFirstChangeNotificationW(wide.as_ptr(), 0, mask) };
            if handle.is_null() || handle as isize == INVALID_HANDLE_VALUE {
                None
            } else {
                Some(Self { handle })
            }
        }

        pub fn wait_changed(&self, timeout_ms: u32) -> bool {
            // SAFETY: `self.handle` is valid and non-null until `Drop`.
            let res = unsafe { WaitForSingleObject(self.handle, timeout_ms) };
            if res == WAIT_OBJECT_0 {
                // SAFETY: Re-arm notification handle for subsequent directory changes (e.g. atomic rename).
                unsafe {
                    let _ = FindNextChangeNotification(self.handle);
                }
                true
            } else {
                false
            }
        }
    }

    impl Drop for DirectoryChangeWatcher {
        fn drop(&mut self) {
            if !self.handle.is_null() && self.handle as isize != INVALID_HANDLE_VALUE {
                // SAFETY: Closing valid notification handle exactly once on Drop.
                unsafe {
                    let _ = FindCloseChangeNotification(self.handle);
                }
            }
        }
    }

    pub fn trim_process_working_set() {
        // SAFETY: Passing `usize::MAX` for min/max trims unused pages from the current process working set.
        unsafe {
            let proc_handle = GetCurrentProcess();
            let _ = SetProcessWorkingSetSizeEx(proc_handle, usize::MAX, usize::MAX, 0);
        }
    }

    /// Writes raw PNG bytes onto the Windows clipboard under registered format `"PNG"`, preserving RGBA alpha.
    pub fn write_png_to_clipboard(hwnd_addr: usize, png_bytes: &[u8]) -> Result<(), String> {
        if png_bytes.is_empty() {
            return Err("PNG clipboard payload is empty".into());
        }
        if hwnd_addr == 0 {
            return Err("Missing parent HWND for Windows clipboard ownership".into());
        }
        let hwnd = hwnd_addr as *mut c_void;
        let wide_name: [u16; 4] = [b'P' as u16, b'N' as u16, b'G' as u16, 0];
        // SAFETY: `wide_name` is NUL-terminated UTF-16.
        let fmt = unsafe { RegisterClipboardFormatW(wide_name.as_ptr()) };
        if fmt == 0 {
            return Err("RegisterClipboardFormatW(\"PNG\") failed".into());
        }

        // SAFETY: `GlobalAlloc` allocates `png_bytes.len()` movable bytes for clipboard ownership transfer.
        let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, png_bytes.len()) };
        if hmem.is_null() {
            return Err("GlobalAlloc failed for PNG clipboard payload".into());
        }
        // SAFETY: `hmem` is valid and non-null.
        let locked = unsafe { GlobalLock(hmem) };
        if locked.is_null() {
            // SAFETY: `hmem` is not owned by the clipboard yet.
            unsafe { GlobalFree(hmem) };
            return Err("GlobalLock failed for PNG clipboard payload".into());
        }
        // SAFETY: `locked` points to `png_bytes.len()` writable bytes non-overlapping with `png_bytes`.
        unsafe {
            ptr::copy_nonoverlapping(png_bytes.as_ptr(), locked.cast::<u8>(), png_bytes.len());
            GlobalUnlock(hmem);
        }

        let mut opened = false;
        for _ in 0..6 {
            // SAFETY: Valid `hwnd` owns the clipboard so `EmptyClipboard` + `SetClipboardData` succeed.
            if unsafe { OpenClipboard(hwnd) } != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if !opened {
            // SAFETY: Clipboard open failed; we still own `hmem`.
            unsafe { GlobalFree(hmem) };
            return Err("Unable to open Windows clipboard".into());
        }

        // SAFETY: Clipboard is currently open by this thread.
        let set_res = unsafe {
            EmptyClipboard();
            SetClipboardData(fmt, hmem)
        };
        // SAFETY: Always close clipboard after `OpenClipboard` succeeds.
        unsafe { CloseClipboard() };

        if set_res.is_null() {
            // SAFETY: `SetClipboardData` failed, so ownership did not transfer.
            unsafe { GlobalFree(hmem) };
            return Err("SetClipboardData(\"PNG\") failed".into());
        }
        Ok(())
    }

    pub fn set_window_alpha(hwnd: *mut c_void, opacity: f32) -> Result<(), String> {
        if hwnd.is_null() {
            return Err("null window handle".into());
        }
        if !opacity.is_finite() {
            return Err("non-finite window opacity".into());
        }
        let alpha = (opacity.clamp(0.25, 1.0) * 255.0).round() as u8;
        // SAFETY: Valid Win32 HWND from Tauri main window.
        unsafe {
            let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, cur | WS_EX_LAYERED);
            if SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA) == 0 {
                return Err("SetLayeredWindowAttributes failed".into());
            }
        }
        Ok(())
    }
}

struct CachedHandEval {
    asset_id: String,
    hand_pose: HandPoseState,
    turntable: TurntableDeg,
    eval: Arc<HandEvalOutput>,
}

struct CachedRefPhoto {
    width: u32,
    height: u32,
    rgba8: Arc<Vec<u8>>,
    preview_w: u32,
    preview_h: u32,
    preview_rgba8: Arc<Vec<u8>>,
}

struct InnerState {
    engine: Mutex<Option<FormCoreEngine>>,
    current_asset_id: Mutex<String>,
    cached_mesh: Mutex<Arc<FormMesh>>,
    slot_asset_ids: Mutex<[String; MAX_SCENE_SLOTS]>,
    slot_custom_paths: Mutex<[Option<PathBuf>; MAX_SCENE_SLOTS]>,
    slot_meshes: Mutex<[Option<Arc<FormMesh>>; MAX_SCENE_SLOTS]>,
    slot_hand_rigs: Mutex<[Option<Arc<HandRigSkeleton>>; MAX_SCENE_SLOTS]>,
    active_transform_axis: Mutex<Option<u8>>,
    cached_custom_gobo: Mutex<Option<Arc<CpuTextureMipChain>>>,
    cached_custom_matcap: Mutex<Option<Arc<CpuTextureMipChain>>>,
    cached_ref_photo: Mutex<Option<CachedRefPhoto>>,
    cached_rig_map: Mutex<Option<RigBoneMap>>,
    cached_hand_rig: Mutex<Option<Arc<HandRigSkeleton>>>,
    cached_hand_eval: Mutex<Option<CachedHandEval>>,
    parsed_state_cache: Mutex<Option<(String, Arc<HeliodonState>)>>,
    gizmo: Mutex<GizmoController>,
    last_mesh_report: Mutex<Option<MeshOptimizationReport>>,
    window_opacity: Mutex<f32>,
    msaa_enabled: Mutex<bool>,
    shadow_map_size: Mutex<u32>,
    saved_studio_bounds: Mutex<Option<(i32, i32, u32, u32)>>,
    data_dir: PathBuf,
    preset_store: PresetStore,
    hand_pose_store: HandPoseStore,
    session_sync: Mutex<SessionSync>,
    bridge_enabled: Arc<AtomicBool>,
    bridge_watcher_started: AtomicBool,
    manifest: AssetManifest,
    user_assets_dir: PathBuf,
}

pub struct AppState(Arc<InnerState>);

impl AppState {
    fn new() -> Self {
        let data_dir = default_heliodon_data_dir();
        let manifest = AssetManifest::from_embedded().unwrap_or(AssetManifest {
            schema_version: 1,
            user_assets_dir_rel: "assets/user".to_string(),
            default_fallback_asset_id: "proc_sphere".to_string(),
            user_supplied_assets: Vec::new(),
        });
        let user_assets_dir = data_dir.join(&manifest.user_assets_dir_rel);
        let default_mesh = Arc::new(
            generate_procedural("proc_sphere")
                .unwrap_or_else(|| FormMesh::new("proc_sphere", Vec::new(), Vec::new())),
        );
        Self(Arc::new(InnerState {
            engine: Mutex::new(None),
            current_asset_id: Mutex::new(String::from("proc_sphere")),
            cached_mesh: Mutex::new(Arc::clone(&default_mesh)),
            slot_asset_ids: Mutex::new([
                String::from("proc_sphere"),
                String::new(),
                String::new(),
                String::new(),
            ]),
            slot_custom_paths: Mutex::new([None, None, None, None]),
            slot_meshes: Mutex::new([Some(default_mesh), None, None, None]),
            slot_hand_rigs: Mutex::new([None, None, None, None]),
            active_transform_axis: Mutex::new(None),
            cached_custom_gobo: Mutex::new(None),
            cached_custom_matcap: Mutex::new(None),
            cached_ref_photo: Mutex::new(None),
            cached_rig_map: Mutex::new(None),
            cached_hand_rig: Mutex::new(None),
            cached_hand_eval: Mutex::new(None),
            parsed_state_cache: Mutex::new(None),
            gizmo: Mutex::new(GizmoController::default()),
            last_mesh_report: Mutex::new(None),
            window_opacity: Mutex::new(1.0),
            msaa_enabled: Mutex::new(true),
            shadow_map_size: Mutex::new(DEFAULT_SHADOW_MAP_SIZE),
            saved_studio_bounds: Mutex::new(None),
            preset_store: PresetStore::new(&data_dir),
            hand_pose_store: HandPoseStore::new(&data_dir),
            session_sync: Mutex::new(SessionSync::new(&data_dir, SourceApp::DesktopPc)),
            bridge_enabled: Arc::new(AtomicBool::new(false)),
            bridge_watcher_started: AtomicBool::new(false),
            data_dir,
            manifest,
            user_assets_dir,
        }))
    }
}

fn parse_state_cached(inner: &InnerState, state_json: &str) -> Result<Arc<HeliodonState>, String> {
    if let Ok(guard) = inner.parsed_state_cache.lock() {
        if let Some((ref raw, ref parsed)) = *guard {
            if raw == state_json {
                return Ok(Arc::clone(parsed));
            }
        }
    }
    let parsed = Arc::new(HeliodonState::from_json_str(state_json).map_err(|e| e.to_string())?);
    if let Ok(mut guard) = inner.parsed_state_cache.lock() {
        *guard = Some((state_json.to_string(), Arc::clone(&parsed)));
    }
    Ok(parsed)
}

fn lock_engine_recover(
    mutex: &Mutex<Option<FormCoreEngine>>,
) -> std::sync::MutexGuard<'_, Option<FormCoreEngine>> {
    mutex.lock().unwrap_or_else(|poison| {
        let mut guard = poison.into_inner();
        *guard = None;
        guard
    })
}

fn ensure_engine<'a>(
    guard: &'a mut Option<FormCoreEngine>,
    inner: &InnerState,
) -> Result<&'a mut FormCoreEngine, String> {
    if guard.is_none() {
        let msaa_enabled = *inner.msaa_enabled.lock().unwrap_or_else(|p| p.into_inner());
        let shadow_map_size = *inner
            .shadow_map_size
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let mut engine = FormCoreEngine::new_headless(HeadlessConfig {
            profile: SurfaceTargetProfile::DesktopOrKrita,
            msaa_enabled: Some(msaa_enabled),
            shadow_map_size_override: Some(shadow_map_size),
            ..Default::default()
        })
        .map_err(|e| format!("FormCore GPU init failed: {e}"))?;
        if let Ok(slot_meshes) = inner.slot_meshes.lock() {
            let slot_rigs = inner.slot_hand_rigs.lock().ok();
            let mut restored_any = false;
            for (i, mesh_opt) in slot_meshes.iter().enumerate() {
                if let Some(ref mesh) = mesh_opt {
                    if !mesh.vertices.is_empty() && !mesh.indices.is_empty() {
                        let _ = engine.set_slot_mesh_shared(i, Arc::clone(mesh));
                        restored_any = true;
                    }
                    let rig_opt = slot_rigs
                        .as_ref()
                        .and_then(|g| g.get(i))
                        .and_then(|r| r.as_ref().map(Arc::clone));
                    engine.set_slot_hand_rig(i, rig_opt);
                } else {
                    engine.clear_slot_mesh(i);
                }
            }
            if !restored_any {
                if let Ok(cached) = inner.cached_mesh.lock() {
                    if !cached.vertices.is_empty() && !cached.indices.is_empty() {
                        let _ = engine.set_mesh_shared(Arc::clone(&cached));
                    }
                }
            }
        } else if let Ok(cached) = inner.cached_mesh.lock() {
            if !cached.vertices.is_empty() && !cached.indices.is_empty() {
                let _ = engine.set_mesh_shared(Arc::clone(&cached));
            }
        }
        if let Ok(axis) = inner.active_transform_axis.lock() {
            engine.set_active_transform_axis(*axis);
        }
        if let Ok(gobo) = inner.cached_custom_gobo.lock() {
            if let Some(ref chain) = *gobo {
                let _ = engine.set_custom_gobo_mips(chain);
            }
        }
        if let Ok(matcap) = inner.cached_custom_matcap.lock() {
            if let Some(ref chain) = *matcap {
                let _ = engine.set_custom_matcap_mips(chain);
            }
        }
        if let Ok(ref_photo) = inner.cached_ref_photo.lock() {
            if let Some(ref cached) = *ref_photo {
                let _ = engine.load_ref_photo_rgba8(cached.width, cached.height, &cached.rgba8);
            }
        }
        *guard = Some(engine);
    }
    guard
        .as_mut()
        .ok_or_else(|| "FormCore engine unavailable".to_string())
}

fn validate_local_mesh_path(raw: &str) -> Result<PathBuf, String> {
    let clean = raw.trim();
    if clean.is_empty() {
        return Err("mesh path must not be empty".to_string());
    }
    if clean.starts_with("\\\\") || clean.starts_with("//") {
        return Err("network/UNC and device paths are not permitted".to_string());
    }
    let path_ref = Path::new(clean);
    let ext = path_ref
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "glb" | "gltf" | "obj" | "fbx") {
        return Err(format!("unsupported mesh format '.{ext}'"));
    }
    let canonical = std::fs::canonicalize(path_ref)
        .map_err(|e| format!("unable to resolve local mesh path: {e}"))?;
    let meta = std::fs::metadata(&canonical)
        .map_err(|e| format!("unable to stat mesh file: {e}"))?;
    if !meta.is_file() {
        return Err("mesh path must refer to a regular file".to_string());
    }
    if meta.len() > MAX_IMPORT_MESH_BYTES {
        return Err(format!(
            "mesh file exceeds 256 MiB cap ({} bytes)",
            meta.len()
        ));
    }
    Ok(canonical)
}

fn pack_mesh_binary_frame(mesh: &FormMesh) -> Result<Vec<u8>, String> {
    let id_bytes = mesh.asset_id.as_bytes();
    let v_bytes: &[u8] = bytemuck::cast_slice(&mesh.vertices);
    let i_bytes: &[u8] = bytemuck::cast_slice(&mesh.indices);
    let id_len = u32::try_from(id_bytes.len()).map_err(|_| "asset_id too long".to_string())?;
    let v_len = u32::try_from(v_bytes.len()).map_err(|_| "vertex buffer too large".to_string())?;
    let i_len = u32::try_from(i_bytes.len()).map_err(|_| "index buffer too large".to_string())?;

    let total = 12usize
        .checked_add(id_bytes.len())
        .and_then(|n| n.checked_add(v_bytes.len()))
        .and_then(|n| n.checked_add(i_bytes.len()))
        .ok_or_else(|| "mesh payload size overflow".to_string())?;

    let mut frame = Vec::with_capacity(total);
    frame.extend_from_slice(&id_len.to_le_bytes());
    frame.extend_from_slice(&v_len.to_le_bytes());
    frame.extend_from_slice(&i_len.to_le_bytes());
    frame.extend_from_slice(id_bytes);
    frame.extend_from_slice(v_bytes);
    frame.extend_from_slice(i_bytes);
    Ok(frame)
}

fn store_loaded_rigs(
    inner: &InnerState,
    mesh: &Arc<FormMesh>,
    rig_map: Option<RigBoneMap>,
    hand_rig: Option<Arc<HandRigSkeleton>>,
    asset_id: &str,
) {
    if let Ok(mut cached) = inner.cached_mesh.lock() {
        *cached = Arc::clone(mesh);
    }
    if let Ok(mut rm) = inner.cached_rig_map.lock() {
        *rm = rig_map;
    }
    if let Ok(mut hr) = inner.cached_hand_rig.lock() {
        *hr = hand_rig.clone();
    }
    if let Ok(mut he) = inner.cached_hand_eval.lock() {
        *he = None;
    }
    if let Ok(mut cur) = inner.current_asset_id.lock() {
        *cur = asset_id.to_string();
    }
    if let Ok(mut sa) = inner.slot_asset_ids.lock() {
        sa[0] = asset_id.to_string();
    }
    if let Ok(mut sm) = inner.slot_meshes.lock() {
        sm[0] = Some(Arc::clone(mesh));
    }
    if let Ok(mut sr) = inner.slot_hand_rigs.lock() {
        sr[0] = hand_rig;
    }
}

fn store_slot_loaded_rigs(
    inner: &InnerState,
    slot_idx: usize,
    mesh: &Arc<FormMesh>,
    rig_map: Option<RigBoneMap>,
    hand_rig: Option<Arc<HandRigSkeleton>>,
    asset_id: &str,
    custom_path: Option<PathBuf>,
) {
    if slot_idx >= MAX_SCENE_SLOTS {
        return;
    }
    if slot_idx == 0 {
        store_loaded_rigs(inner, mesh, rig_map, hand_rig.clone(), asset_id);
    } else if hand_rig.is_some() {
        if let Ok(mut he) = inner.cached_hand_eval.lock() {
            *he = None;
        }
    }
    if let Ok(mut sa) = inner.slot_asset_ids.lock() {
        sa[slot_idx] = asset_id.to_string();
    }
    if let Ok(mut sm) = inner.slot_meshes.lock() {
        sm[slot_idx] = Some(Arc::clone(mesh));
    }
    if let Ok(mut sr) = inner.slot_hand_rigs.lock() {
        sr[slot_idx] = hand_rig;
    }
    if let Ok(mut sp) = inner.slot_custom_paths.lock() {
        sp[slot_idx] = custom_path;
    }
}

fn clear_slot_cache(inner: &InnerState, slot_idx: usize) {
    if slot_idx >= MAX_SCENE_SLOTS {
        return;
    }
    if let Ok(mut sa) = inner.slot_asset_ids.lock() {
        sa[slot_idx].clear();
    }
    if let Ok(mut sm) = inner.slot_meshes.lock() {
        sm[slot_idx] = None;
    }
    if let Ok(mut sr) = inner.slot_hand_rigs.lock() {
        sr[slot_idx] = None;
    }
    if let Ok(mut sp) = inner.slot_custom_paths.lock() {
        sp[slot_idx] = None;
    }
    if let Ok(mut he) = inner.cached_hand_eval.lock() {
        *he = None;
    }
}

type SyncedMeshRig = (Arc<FormMesh>, Option<RigBoneMap>, Option<Arc<HandRigSkeleton>>);

fn load_asset_fast(inner: &InnerState, asset_id: &str) -> Result<SyncedMeshRig, String> {
    if let Ok(Some((mesh, hand_rig))) = load_builtin_shared(asset_id) {
        return Ok((mesh, None, hand_rig));
    }
    let loaded = load_asset_from_manifest(&inner.manifest, asset_id, &inner.user_assets_dir)
        .map_err(|e| e.to_string())?;
    Ok((
        Arc::new(loaded.mesh),
        loaded.rig_map,
        loaded.hand_rig.map(Arc::new),
    ))
}

enum SlotSyncAction {
    Load {
        slot_idx: usize,
        asset_id: String,
        loaded: SyncedMeshRig,
        custom_path: Option<PathBuf>,
    },
    Clear {
        slot_idx: usize,
    },
}

fn sync_slots_if_needed(
    inner: &InnerState,
    parsed: &HeliodonState,
) -> Result<Vec<SlotSyncAction>, String> {
    let resolved = parsed.resolved_scene_slots();
    let cur_ids = inner
        .slot_asset_ids
        .lock()
        .map_err(|_| "slot asset_id lock poisoned".to_string())?
        .clone();
    let has_meshes: [bool; MAX_SCENE_SLOTS] = {
        let sm = inner
            .slot_meshes
            .lock()
            .map_err(|_| "slot meshes lock poisoned".to_string())?;
        std::array::from_fn(|i| sm[i].is_some())
    };
    let custom_paths = inner
        .slot_custom_paths
        .lock()
        .map_err(|_| "slot custom paths lock poisoned".to_string())?
        .clone();

    let mut actions = Vec::new();
    for (i, slot) in resolved.iter().enumerate() {
        if slot.enabled && !slot.asset_id.is_empty() && is_valid_logical_asset_id(&slot.asset_id) {
            if cur_ids[i] != slot.asset_id || !has_meshes[i] {
                let mut custom_used: Option<PathBuf> = None;
                let loaded = if let Some(ref cpath) = custom_paths[i] {
                    if cpath.is_file() {
                        custom_used = Some(cpath.clone());
                        let imported = import_mesh_from_file_with_budget(
                            cpath,
                            Some(&slot.asset_id),
                            None,
                            MeshOptimizationBudget::default(),
                        )
                        .map_err(|e| e.to_string())?;
                        (
                            Arc::new(imported.mesh),
                            imported.rig_map,
                            imported.hand_rig.map(Arc::new),
                        )
                    } else {
                        load_asset_fast(inner, &slot.asset_id)?
                    }
                } else {
                    load_asset_fast(inner, &slot.asset_id)?
                };
                actions.push(SlotSyncAction::Load {
                    slot_idx: i,
                    asset_id: slot.asset_id.clone(),
                    loaded,
                    custom_path: custom_used,
                });
            }
        } else if !cur_ids[i].is_empty() || has_meshes[i] {
            actions.push(SlotSyncAction::Clear { slot_idx: i });
        }
    }
    Ok(actions)
}

fn apply_synced_slots(
    inner: &InnerState,
    engine: &mut FormCoreEngine,
    actions: Vec<SlotSyncAction>,
) -> Result<(), String> {
    for act in actions {
        match act {
            SlotSyncAction::Load {
                slot_idx,
                asset_id,
                loaded: (mesh, rig_map, hand_rig),
                custom_path,
            } => {
                engine
                    .set_slot_mesh_shared(slot_idx, Arc::clone(&mesh))
                    .map_err(|e| e.to_string())?;
                engine.set_slot_hand_rig(slot_idx, hand_rig.clone());
                store_slot_loaded_rigs(
                    inner,
                    slot_idx,
                    &mesh,
                    rig_map,
                    hand_rig,
                    &asset_id,
                    custom_path,
                );
            }
            SlotSyncAction::Clear { slot_idx } => {
                engine.clear_slot_mesh(slot_idx);
                clear_slot_cache(inner, slot_idx);
            }
        }
    }
    Ok(())
}

fn active_hand_rig_and_asset(
    inner: &InnerState,
    parsed: &HeliodonState,
) -> Option<(String, Arc<HandRigSkeleton>)> {
    let slots = parsed.resolved_scene_slots();
    let active_idx = (parsed.active_slot as usize).min(MAX_SCENE_SLOTS - 1);
    if let Ok(sr) = inner.slot_hand_rigs.lock() {
        if slots[active_idx].enabled {
            if let Some(ref rig) = sr[active_idx] {
                return Some((slots[active_idx].asset_id.clone(), Arc::clone(rig)));
            }
        }
        for i in 0..MAX_SCENE_SLOTS {
            if slots[i].enabled {
                if let Some(ref rig) = sr[i] {
                    return Some((slots[i].asset_id.clone(), Arc::clone(rig)));
                }
            }
        }
    }
    inner
        .cached_hand_rig
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|r| (parsed.asset.asset_id.clone(), Arc::clone(r))))
}

fn evaluate_hand_cached(
    inner: &InnerState,
    parsed: &HeliodonState,
) -> Option<Arc<HandEvalOutput>> {
    let (hand_asset_id, skel) = active_hand_rig_and_asset(inner, parsed)?;
    if let Ok(guard) = inner.cached_hand_eval.lock() {
        if let Some(ref cached) = *guard {
            if cached.asset_id == hand_asset_id
                && cached.hand_pose == parsed.asset.hand_pose
                && cached.turntable == parsed.asset.turntable_deg
            {
                return Some(Arc::clone(&cached.eval));
            }
        }
    }
    let eval = Arc::new(evaluate_hand_rig(
        &skel,
        &parsed.asset.hand_pose,
        &parsed.asset.turntable_deg,
    ));
    if let Ok(mut guard) = inner.cached_hand_eval.lock() {
        *guard = Some(CachedHandEval {
            asset_id: hand_asset_id,
            hand_pose: parsed.asset.hand_pose.clone(),
            turntable: parsed.asset.turntable_deg,
            eval: Arc::clone(&eval),
        });
    }
    Some(eval)
}

fn compute_skinning_for_state(
    inner: &InnerState,
    parsed: &HeliodonState,
) -> Option<SkinningUniforms> {
    if let Some(eval) = evaluate_hand_cached(inner, parsed) {
        return Some(eval.skinning);
    }
    if let Ok(guard) = inner.cached_rig_map.lock() {
        if let Some(ref map) = *guard {
            return Some(build_skinned_matrices(
                Some(map),
                &parsed.asset.rig_pose_deg,
                &parsed.asset.turntable_deg,
            ));
        }
    }
    None
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GizmoHoverDto {
    hovered_light_idx: i32,
    selected_light_idx: i32,
    dragging_light_idx: i32,
    kind: u32,
    kelvin: u32,
    intensity_pct: u32,
    screen_x: f32,
    screen_y: f32,
    occluded: bool,
    visible: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GizmoActionResultDto {
    changed: bool,
    hit_light: i32,
    animating: bool,
    hit: bool,
    state_json: Option<String>,
    hover_info: GizmoHoverDto,
}

fn build_hover_dto(
    gizmo: &GizmoController,
    state: &HeliodonState,
    view_w: f32,
    view_h: f32,
) -> GizmoHoverDto {
    let cam_dir = spherical_to_dir(state.camera.yaw_deg, state.camera.pitch_deg);
    let info = gizmo.hover_info(state, view_w.max(1.0), view_h.max(1.0), |wp| {
        let along = wp.dot(cam_dir);
        if along >= 0.0 {
            return false;
        }
        (wp.length_squared() - along * along) < (0.52 * 0.52)
    });
    GizmoHoverDto {
        hovered_light_idx: info.hovered_light_idx,
        selected_light_idx: info.selected_light_idx,
        dragging_light_idx: info.dragging_light_idx,
        kind: info.kind,
        kelvin: info.kelvin,
        intensity_pct: info.intensity_pct,
        screen_x: info.screen_x,
        screen_y: info.screen_y,
        occluded: info.occluded,
        visible: info.visible,
    }
}

#[tauri::command]
async fn render_native_preview_rgba8(
    state: tauri::State<'_, AppState>,
    state_json: String,
    width: u32,
    height: u32,
    dpr: Option<f32>,
) -> Result<Response, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = parse_state_cached(&inner, &state_json)?;
        let clean_dpr = dpr.filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1.0).clamp(1.0, 4.0);

        let slot_actions = sync_slots_if_needed(&inner, &parsed)?;
        let gizmo_pair: Option<(GizmoUniforms, GizmoUniforms)> =
            if parsed.ui.gizmos_visible && parsed.material.preset != formcore::MaterialPreset::MatCap
            {
                let g = inner.gizmo.lock().map_err(|_| "gizmo lock poisoned".to_string())?;
                Some((
                    g.build_gizmo_uniforms(&parsed, 0),
                    g.build_gizmo_uniforms(&parsed, 1),
                ))
            } else {
                None
            };

        let mut payload = Vec::new();
        let (frame_w, frame_h) = {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            let max_dim = MAX_RENDER_DIM.min(engine.max_texture_dimension_2d()).max(64);
            let w = width.clamp(64, max_dim);
            let h = height.clamp(64, max_dim);
            apply_synced_slots(&inner, engine, slot_actions)?;
            let active_axis = inner.active_transform_axis.lock().ok().and_then(|g| *g);
            engine.set_active_transform_axis(active_axis);
            let skin_override = compute_skinning_for_state(&inner, &parsed);
            let (rw, rh, _) = engine
                .render_full_to_rgba8_into(
                    &parsed,
                    skin_override.as_ref(),
                    gizmo_pair.as_ref().map(|(f, b)| (f, b)),
                    w,
                    h,
                    clean_dpr,
                    false,
                    false,
                    8,
                    &mut payload,
                )
                .map_err(|e| e.to_string())?;
            (rw, rh)
        };

        payload[0..4].copy_from_slice(&frame_w.to_le_bytes());
        payload[4..8].copy_from_slice(&frame_h.to_le_bytes());
        Ok(Response::new(payload))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_render_quality(
    state: tauri::State<'_, AppState>,
    msaa_enabled: bool,
    shadow_map_size: Option<u32>,
) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let msaa_changed = {
            let mut flag = inner
                .msaa_enabled
                .lock()
                .map_err(|_| "msaa lock poisoned".to_string())?;
            if *flag == msaa_enabled {
                false
            } else {
                *flag = msaa_enabled;
                true
            }
        };
        let (shadow_changed, effective_shadow) = {
            let mut guard = inner
                .shadow_map_size
                .lock()
                .map_err(|_| "shadow_map_size lock poisoned".to_string())?;
            if let Some(req) = shadow_map_size {
                let target = req.clamp(512, 2048);
                if *guard == target {
                    (false, target)
                } else {
                    *guard = target;
                    (true, target)
                }
            } else {
                (false, *guard)
            }
        };
        if msaa_changed || shadow_changed {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            if let Some(ref mut engine) = *engine_guard {
                engine.set_quality_settings(msaa_enabled, Some(effective_shadow));
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn trim_idle_memory(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            if let Some(ref mut engine) = *engine_guard {
                engine.release_transient_gpu_memory();
            }
        }
        #[cfg(target_os = "windows")]
        win32::trim_process_working_set();
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn render_png_internal(
    inner: &InnerState,
    state_json: &str,
    width: u32,
    height: u32,
    transparent_bg: bool,
) -> Result<Vec<u8>, String> {
    let parsed = HeliodonState::from_json_str(state_json).map_err(|e| e.to_string())?;
    let slot_actions = sync_slots_if_needed(inner, &parsed)?;

    let mut engine_guard = lock_engine_recover(&inner.engine);
    let engine = ensure_engine(&mut engine_guard, inner)?;
    let max_dim = MAX_RENDER_DIM.min(engine.max_texture_dimension_2d()).max(64);
    let w = width.clamp(64, max_dim);
    let h = height.clamp(64, max_dim);
    apply_synced_slots(inner, engine, slot_actions)?;
    let skin_override = compute_skinning_for_state(inner, &parsed);
    let rendered = engine
        .render_snapshot_to_rgba8(
            &parsed,
            skin_override.as_ref(),
            w,
            h,
            transparent_bg,
        )
        .map_err(|e| e.to_string())?;
    encode_rgba8_png_with_state(rendered.width, rendered.height, &rendered.rgba8, &parsed)
        .map_err(|e| e.to_string())
}

fn render_contact_sheet_png_internal(
    inner: &InnerState,
    state_json: &str,
    tile_width: u32,
    tile_height: u32,
    transparent_bg: bool,
) -> Result<Vec<u8>, String> {
    let parsed = HeliodonState::from_json_str(state_json).map_err(|e| e.to_string())?;
    let slot_actions = sync_slots_if_needed(inner, &parsed)?;

    let mut engine_guard = lock_engine_recover(&inner.engine);
    let engine = ensure_engine(&mut engine_guard, inner)?;
    let tw = tile_width.clamp(128, 1024);
    let th = tile_height.clamp(128, 1024);
    apply_synced_slots(inner, engine, slot_actions)?;
    let skin_override = compute_skinning_for_state(inner, &parsed);
    engine
        .render_contact_sheet_3slot_png(&parsed, skin_override.as_ref(), tw, th, transparent_bg)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn export_contact_sheet_png_bytes(
    state: tauri::State<'_, AppState>,
    state_json: String,
    tile_width: u32,
    tile_height: u32,
    transparent_bg: bool,
) -> Result<Response, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let png = render_contact_sheet_png_internal(
            &inner,
            &state_json,
            tile_width,
            tile_height,
            transparent_bg,
        )?;
        Ok(Response::new(png))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn copy_contact_sheet_to_clipboard(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    state_json: String,
    tile_width: u32,
    tile_height: u32,
    transparent_bg: bool,
) -> Result<usize, String> {
    #[cfg(target_os = "windows")]
    let hwnd_addr = window.hwnd().map_err(|e| e.to_string())?.0 as usize;
    #[cfg(not(target_os = "windows"))]
    let _ = &window;
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let png = render_contact_sheet_png_internal(
            &inner,
            &state_json,
            tile_width,
            tile_height,
            transparent_bg,
        )?;
        let len = png.len();
        #[cfg(target_os = "windows")]
        win32::write_png_to_clipboard(hwnd_addr, &png)?;
        Ok(len)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn export_png_bytes(
    state: tauri::State<'_, AppState>,
    state_json: String,
    width: u32,
    height: u32,
    transparent_bg: bool,
) -> Result<Response, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let png = render_png_internal(&inner, &state_json, width, height, transparent_bg)?;
        Ok(Response::new(png))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn copy_png_to_clipboard(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    state_json: String,
    width: u32,
    height: u32,
    transparent_bg: bool,
) -> Result<usize, String> {
    #[cfg(target_os = "windows")]
    let hwnd_addr = window.hwnd().map_err(|e| e.to_string())?.0 as usize;
    #[cfg(not(target_os = "windows"))]
    let _ = &window;
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let png = render_png_internal(&inner, &state_json, width, height, transparent_bg)?;
        let len = png.len();
        #[cfg(target_os = "windows")]
        win32::write_png_to_clipboard(hwnd_addr, &png)?;
        Ok(len)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectedGizmoDto {
    idx: usize,
    x: f32,
    y: f32,
    depth: f32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ViewportOverlaysDto {
    gizmo_points: Vec<ProjectedGizmoDto>,
    hand_fingers: Vec<ProjectedFingerCapsule>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportedMeshSummaryDto {
    asset_id: String,
    vertex_count: usize,
    index_count: usize,
    optimization_report: Option<MeshOptimizationReport>,
}

fn header_str(request: &Request<'_>, name: &str) -> Option<String> {
    request
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
}

fn decode_percent_ascii(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UserModelDto {
    asset_id: String,
    filename: String,
    ext: String,
    size_bytes: u64,
}

fn reapply_window_opacity(window: &tauri::WebviewWindow, opacity: f32) {
    #[cfg(target_os = "windows")]
    {
        let clamped = opacity.clamp(0.25, 1.0);
        if clamped >= 0.999 {
            return;
        }
        let win_clone = window.clone();
        let _ = window.run_on_main_thread(move || {
            if let Ok(hwnd) = win_clone.hwnd() {
                let _ = win32::set_window_alpha(hwnd.0, clamped);
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, opacity);
}

#[tauri::command]
fn set_always_on_top(
    state: tauri::State<'_, AppState>,
    window: tauri::WebviewWindow,
    on_top: bool,
) -> Result<(), String> {
    window.set_always_on_top(on_top).map_err(|e| e.to_string())?;
    let opacity = *state
        .0
        .window_opacity
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    reapply_window_opacity(&window, opacity);
    Ok(())
}

#[tauri::command]
fn set_compact_mode(
    state: tauri::State<'_, AppState>,
    window: tauri::WebviewWindow,
    compact: bool,
) -> Result<(), String> {
    if compact {
        if window.is_maximized().unwrap_or(false) {
            let _ = window.unmaximize();
        }
        if let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) {
            if size.width >= 480 && size.height >= 420 {
                if let Ok(mut guard) = state.0.saved_studio_bounds.lock() {
                    *guard = Some((pos.x, pos.y, size.width, size.height));
                }
            }
        }
        let _ = window.set_maximizable(false);
        window.set_decorations(false).map_err(|e| e.to_string())?;
        window
            .set_min_size(Some(tauri::LogicalSize::new(300.0, 360.0)))
            .map_err(|e| e.to_string())?;
        window
            .set_size(tauri::LogicalSize::new(340.0, 440.0))
            .map_err(|e| e.to_string())?;
    } else {
        let _ = window.set_maximizable(true);
        window.set_decorations(true).map_err(|e| e.to_string())?;
        window
            .set_min_size(Some(tauri::LogicalSize::new(320.0, 380.0)))
            .map_err(|e| e.to_string())?;
        let saved = state
            .0
            .saved_studio_bounds
            .lock()
            .ok()
            .and_then(|g| *g);
        if let Some((x, y, w, h)) = saved {
            window
                .set_size(tauri::PhysicalSize::new(w, h))
                .map_err(|e| e.to_string())?;
            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        } else {
            window
                .set_size(tauri::LogicalSize::new(1280.0, 800.0))
                .map_err(|e| e.to_string())?;
        }
    }
    let opacity = *state
        .0
        .window_opacity
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    reapply_window_opacity(&window, opacity);
    Ok(())
}

#[tauri::command]
fn set_window_opacity(
    state: tauri::State<'_, AppState>,
    window: tauri::WebviewWindow,
    opacity: f32,
) -> Result<(), String> {
    if !opacity.is_finite() {
        return Err("non-finite window opacity".into());
    }
    let clamped = opacity.clamp(0.25, 1.0);
    if let Ok(mut guard) = state.0.window_opacity.lock() {
        *guard = clamped;
    }
    #[cfg(target_os = "windows")]
    {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        win32::set_window_alpha(hwnd.0, clamped)?;
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (&window, clamped);
    Ok(())
}

#[tauri::command]
fn start_window_drag(window: tauri::WebviewWindow) -> Result<(), String> {
    window.start_dragging().map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn native_gizmo_pointer_move(
    state: tauri::State<'_, AppState>,
    state_json: String,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
    shift_held: bool,
    alt_held: bool,
    ctrl_held: bool,
) -> Result<GizmoActionResultDto, String> {
    let parsed = parse_state_cached(&state.0, &state_json)?;
    let mut ctrl = StateController::new((*parsed).clone());
    let mesh = Arc::clone(
        &*state
            .0
            .cached_mesh
            .lock()
            .map_err(|_| "mesh lock poisoned".to_string())?,
    );
    let mut g = state
        .0
        .gizmo
        .lock()
        .map_err(|_| "gizmo lock poisoned".to_string())?;
    let changed = g.pointer_move(
        &mut ctrl,
        &mesh,
        x_logical,
        y_logical,
        view_w.max(1.0),
        view_h.max(1.0),
        shift_held,
        alt_held,
        ctrl_held,
    );
    let hover_info = build_hover_dto(&g, ctrl.state(), view_w, view_h);
    let state_json = if g.dragging_idx.is_some() && changed {
        Some(ctrl.export_json().map_err(|e| e.to_string())?)
    } else {
        None
    };
    Ok(GizmoActionResultDto {
        changed,
        hit_light: hover_info.hovered_light_idx,
        animating: g.is_animating(),
        hit: hover_info.hovered_light_idx >= 0,
        state_json,
        hover_info,
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn native_gizmo_pointer_down(
    state: tauri::State<'_, AppState>,
    state_json: String,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
    button: u32,
    shift_held: bool,
    alt_held: bool,
    ctrl_held: bool,
    selected_light_idx: Option<usize>,
) -> Result<GizmoActionResultDto, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = parse_state_cached(&inner, &state_json)?;
        let mut ctrl = StateController::new((*parsed).clone());
        let mesh = Arc::clone(
            &*inner
                .cached_mesh
                .lock()
                .map_err(|_| "mesh lock poisoned".to_string())?,
        );
        let mut g = inner
            .gizmo
            .lock()
            .map_err(|_| "gizmo lock poisoned".to_string())?;
        if let Some(sel) = selected_light_idx {
            let len = ctrl.state().lighting.lights.len();
            if len > 0 {
                g.selected_idx = sel.min(len - 1);
            }
        }
        let hit = g.pointer_down(
            &mut ctrl,
            &mesh,
            x_logical,
            y_logical,
            view_w.max(1.0),
            view_h.max(1.0),
            button,
            shift_held,
            alt_held,
            ctrl_held,
        );
        let hover_info = build_hover_dto(&g, ctrl.state(), view_w, view_h);
        let state_json = if hit.is_some() {
            Some(ctrl.export_json().map_err(|e| e.to_string())?)
        } else {
            None
        };
        Ok(GizmoActionResultDto {
            changed: hit.is_some(),
            hit_light: hit.map(|i| i as i32).unwrap_or(-1),
            animating: g.is_animating(),
            hit: hit.is_some(),
            state_json,
            hover_info,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn native_gizmo_pointer_enter(
    state: tauri::State<'_, AppState>,
    state_json: String,
    view_w: f32,
    view_h: f32,
) -> Result<GizmoActionResultDto, String> {
    let parsed = parse_state_cached(&state.0, &state_json)?;
    let mut g = state
        .0
        .gizmo
        .lock()
        .map_err(|_| "gizmo lock poisoned".to_string())?;
    let changed = g.pointer_enter(&parsed);
    let hover_info = build_hover_dto(&g, &parsed, view_w, view_h);
    Ok(GizmoActionResultDto {
        changed,
        hit_light: hover_info.hovered_light_idx,
        animating: g.is_animating(),
        hit: false,
        state_json: None,
        hover_info,
    })
}

#[tauri::command]
fn native_gizmo_projected_points(
    state: tauri::State<'_, AppState>,
    state_json: String,
    view_w: f32,
    view_h: f32,
) -> Result<Vec<ProjectedGizmoDto>, String> {
    let parsed = parse_state_cached(&state.0, &state_json)?;
    let g = state
        .0
        .gizmo
        .lock()
        .map_err(|_| "gizmo lock poisoned".to_string())?;
    Ok(g.projected_gizmo_points(&parsed, view_w.max(1.0), view_h.max(1.0))
        .into_iter()
        .map(|(idx, x, y, depth)| ProjectedGizmoDto { idx, x, y, depth })
        .collect())
}

#[tauri::command]
fn native_viewport_overlays(
    state: tauri::State<'_, AppState>,
    state_json: String,
    view_w: f32,
    view_h: f32,
    include_hand: bool,
) -> Result<ViewportOverlaysDto, String> {
    let parsed = parse_state_cached(&state.0, &state_json)?;
    let gizmo_points = {
        let g = state
            .0
            .gizmo
            .lock()
            .map_err(|_| "gizmo lock poisoned".to_string())?;
        g.projected_gizmo_points(&parsed, view_w.max(1.0), view_h.max(1.0))
            .into_iter()
            .map(|(idx, x, y, depth)| ProjectedGizmoDto { idx, x, y, depth })
            .collect()
    };
    let hand_fingers = if include_hand {
        if let Some(eval) = evaluate_hand_cached(&state.0, &parsed) {
            project_hand_finger_capsules(&eval, &parsed, view_w, view_h)
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    Ok(ViewportOverlaysDto {
        gizmo_points,
        hand_fingers,
    })
}

#[tauri::command]
fn native_gizmo_pointer_up(
    state: tauri::State<'_, AppState>,
    state_json: String,
    view_w: f32,
    view_h: f32,
) -> Result<GizmoActionResultDto, String> {
    let parsed = parse_state_cached(&state.0, &state_json)?;
    let mut ctrl = StateController::new((*parsed).clone());
    let mut g = state
        .0
        .gizmo
        .lock()
        .map_err(|_| "gizmo lock poisoned".to_string())?;
    let changed = g.pointer_up(&mut ctrl);
    let hover_info = build_hover_dto(&g, ctrl.state(), view_w, view_h);
    Ok(GizmoActionResultDto {
        changed: changed || g.is_animating(),
        hit_light: hover_info.hovered_light_idx,
        animating: g.is_animating(),
        hit: false,
        state_json: None,
        hover_info,
    })
}

#[tauri::command]
fn native_gizmo_pointer_leave(
    state: tauri::State<'_, AppState>,
    state_json: String,
    view_w: f32,
    view_h: f32,
) -> Result<GizmoActionResultDto, String> {
    let parsed = parse_state_cached(&state.0, &state_json)?;
    let mut g = state
        .0
        .gizmo
        .lock()
        .map_err(|_| "gizmo lock poisoned".to_string())?;
    let changed = g.pointer_leave(&parsed);
    let hover_info = build_hover_dto(&g, &parsed, view_w, view_h);
    Ok(GizmoActionResultDto {
        changed,
        hit_light: -1,
        animating: g.is_animating(),
        hit: false,
        state_json: None,
        hover_info,
    })
}

#[tauri::command]
fn native_gizmo_scroll_intensity(
    state: tauri::State<'_, AppState>,
    state_json: String,
    delta_steps: f32,
    view_w: f32,
    view_h: f32,
) -> Result<GizmoActionResultDto, String> {
    let parsed = parse_state_cached(&state.0, &state_json)?;
    let mut ctrl = StateController::new((*parsed).clone());
    let mut g = state
        .0
        .gizmo
        .lock()
        .map_err(|_| "gizmo lock poisoned".to_string())?;
    let changed = g.scroll_intensity(&mut ctrl, delta_steps);
    let hover_info = build_hover_dto(&g, ctrl.state(), view_w, view_h);
    let next_json = if changed {
        Some(ctrl.export_json().map_err(|e| e.to_string())?)
    } else {
        None
    };
    Ok(GizmoActionResultDto {
        changed,
        hit_light: hover_info.selected_light_idx,
        animating: g.is_animating(),
        hit: changed,
        state_json: next_json,
        hover_info,
    })
}

#[tauri::command]
async fn native_gizmo_place_highlight(
    state: tauri::State<'_, AppState>,
    state_json: String,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
) -> Result<GizmoActionResultDto, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = parse_state_cached(&inner, &state_json)?;
        let mut ctrl = StateController::new((*parsed).clone());
        let mesh = Arc::clone(
            &*inner
                .cached_mesh
                .lock()
                .map_err(|_| "mesh lock poisoned".to_string())?,
        );
        let mut g = inner
            .gizmo
            .lock()
            .map_err(|_| "gizmo lock poisoned".to_string())?;
        let idx = g
            .selected_idx
            .min(ctrl.state().lighting.lights.len().saturating_sub(1));
        let hit = g.place_highlight_on_mesh(
            &mut ctrl,
            &mesh,
            x_logical,
            y_logical,
            view_w.max(1.0),
            view_h.max(1.0),
            idx,
        );
        let hover_info = build_hover_dto(&g, ctrl.state(), view_w, view_h);
        let next_json = if hit {
            Some(ctrl.export_json().map_err(|e| e.to_string())?)
        } else {
            None
        };
        Ok(GizmoActionResultDto {
            changed: hit,
            hit_light: idx as i32,
            animating: g.is_animating(),
            hit,
            state_json: next_json,
            hover_info,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn native_gizmo_tick_fade(
    state: tauri::State<'_, AppState>,
    state_json: String,
    dt_ms: f32,
) -> Result<bool, String> {
    let parsed = parse_state_cached(&state.0, &state_json)?;
    let mut g = state
        .0
        .gizmo
        .lock()
        .map_err(|_| "gizmo lock poisoned".to_string())?;
    Ok(g.tick_fade(&parsed, dt_ms.max(0.0)))
}

#[tauri::command]
async fn import_mesh_binary(
    state: tauri::State<'_, AppState>,
    path: String,
    optimize_enabled: Option<bool>,
    max_tris: Option<usize>,
) -> Result<Response, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let verified_path = validate_local_mesh_path(&path)?;
        let budget = MeshOptimizationBudget {
            enabled: optimize_enabled.unwrap_or(true),
            max_tris: max_tris.unwrap_or(45_000).clamp(1_000, 500_000),
            ..Default::default()
        };
        let loaded = import_mesh_from_file_with_budget(&verified_path, None, None, budget)
            .map_err(|e| e.to_string())?;
        if let Ok(mut rep) = inner.last_mesh_report.lock() {
            *rep = loaded.optimization;
        }
        let payload = pack_mesh_binary_frame(&loaded.mesh)?;
        let mesh_arc = Arc::new(loaded.mesh);
        let rig_map = loaded.rig_map;
        let hand_rig = loaded.hand_rig.map(Arc::new);
        let loaded_id = mesh_arc.asset_id.clone();
        {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            engine
                .set_slot_mesh_shared(0, Arc::clone(&mesh_arc))
                .map_err(|e| e.to_string())?;
            engine.set_slot_hand_rig(0, hand_rig.clone());
            store_slot_loaded_rigs(
                &inner,
                0,
                &mesh_arc,
                rig_map,
                hand_rig,
                &loaded_id,
                Some(verified_path),
            );
        }
        Ok(Response::new(payload))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn select_asset(state: tauri::State<'_, AppState>, asset_id: String) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if !is_valid_logical_asset_id(&asset_id) {
            return Err(format!("invalid logical asset_id '{asset_id}'"));
        }
        let (mesh_arc, rig_map, hand_rig) = load_asset_fast(&inner, &asset_id)?;
        {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            engine
                .set_mesh_shared(Arc::clone(&mesh_arc))
                .map_err(|e| e.to_string())?;
            store_loaded_rigs(&inner, &mesh_arc, rig_map, hand_rig, &asset_id);
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn load_asset_binary(
    state: tauri::State<'_, AppState>,
    asset_id: String,
) -> Result<Response, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if !is_valid_logical_asset_id(&asset_id) {
            return Err(format!("invalid logical asset_id '{asset_id}'"));
        }
        let (mesh_arc, rig_map, hand_rig) = load_asset_fast(&inner, &asset_id)?;
        let payload = pack_mesh_binary_frame(&mesh_arc)?;
        {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            engine
                .set_mesh_shared(Arc::clone(&mesh_arc))
                .map_err(|e| e.to_string())?;
            store_loaded_rigs(&inner, &mesh_arc, rig_map, hand_rig, &asset_id);
        }
        Ok(Response::new(payload))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn import_mesh_bytes(
    state: tauri::State<'_, AppState>,
    request: Request<'_>,
) -> Result<ImportedMeshSummaryDto, String> {
    let bytes: Vec<u8> = match request.body() {
        InvokeBody::Raw(raw) => raw.clone(),
        InvokeBody::Json(_) => {
            return Err("expected raw binary upload body for import_mesh_bytes".to_string());
        }
    };
    let filename = header_str(&request, "x-file-name")
        .map(|s| decode_percent_ascii(&s))
        .ok_or_else(|| "missing x-file-name header".to_string())?;
    let optimize_enabled = header_str(&request, "x-optimize-enabled")
        .map(|s| s != "false" && s != "0")
        .unwrap_or(true);
    let max_tris = header_str(&request, "x-max-tris")
        .and_then(|s| s.parse::<usize>().ok());
    let slot_idx = header_str(&request, "x-slot-idx")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    if slot_idx >= MAX_SCENE_SLOTS {
        return Err(format!("slot_idx {slot_idx} out of bounds (0..{})", MAX_SCENE_SLOTS - 1));
    }

    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if bytes.is_empty() || bytes.len() > MAX_IPC_UPLOAD_BYTES {
            return Err("uploaded mesh must be 1 byte..=64 MiB".to_string());
        }
        let name_path = Path::new(filename.trim());
        let ext = name_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "glb" | "gltf" | "obj" | "fbx") {
            return Err(format!("unsupported mesh format '.{ext}'"));
        }
        let stem = name_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("custom_mesh");
        let safe_id = sanitize_asset_id(stem);
        std::fs::create_dir_all(&inner.user_assets_dir)
            .map_err(|e| format!("failed to prepare user assets dir: {e}"))?;
        let dest = inner.user_assets_dir.join(format!("{safe_id}.{ext}"));
        let seq = TMP_UPLOAD_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = inner
            .user_assets_dir
            .join(format!("{safe_id}.{ext}.tmp.{}.{seq}", std::process::id()));
        std::fs::write(&tmp, &bytes).map_err(|e| format!("failed to stage mesh bytes: {e}"))?;
        if let Err(err) = std::fs::rename(&tmp, &dest) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("failed to save uploaded mesh: {err}"));
        }

        let budget = MeshOptimizationBudget {
            enabled: optimize_enabled,
            max_tris: max_tris.unwrap_or(45_000).clamp(1_000, 500_000),
            ..Default::default()
        };
        let loaded = import_mesh_from_file_with_budget(&dest, Some(&safe_id), None, budget)
            .map_err(|e| e.to_string())?;
        if let Ok(mut rep) = inner.last_mesh_report.lock() {
            *rep = loaded.optimization;
        }
        let vertex_count = loaded.mesh.vertices.len();
        let index_count = loaded.mesh.indices.len();
        let optimization_report = loaded.optimization;
        let mesh_arc = Arc::new(loaded.mesh);
        let rig_map = loaded.rig_map;
        let hand_rig = loaded.hand_rig.map(Arc::new);
        let loaded_id = mesh_arc.asset_id.clone();
        {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            engine
                .set_slot_mesh_shared(slot_idx, Arc::clone(&mesh_arc))
                .map_err(|e| e.to_string())?;
            engine.set_slot_hand_rig(slot_idx, hand_rig.clone());
            store_slot_loaded_rigs(
                &inner,
                slot_idx,
                &mesh_arc,
                rig_map,
                hand_rig,
                &loaded_id,
                Some(dest),
            );
        }
        Ok(ImportedMeshSummaryDto {
            asset_id: loaded_id,
            vertex_count,
            index_count,
            optimization_report,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_last_mesh_report(state: tauri::State<'_, AppState>) -> Option<MeshOptimizationReport> {
    state
        .0
        .last_mesh_report
        .lock()
        .ok()
        .and_then(|g| *g)
}

#[tauri::command]
async fn list_user_models(state: tauri::State<'_, AppState>) -> Result<Vec<UserModelDto>, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let mut list = Vec::new();
        let Ok(entries) = std::fs::read_dir(&inner.user_assets_dir) else {
            return Ok(list);
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if !matches!(ext.as_str(), "glb" | "gltf" | "obj" | "fbx") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let asset_id = sanitize_asset_id(stem);
            let filename = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(stem)
                .to_string();
            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            list.push(UserModelDto {
                asset_id,
                filename,
                ext,
                size_bytes,
            });
        }
        list.sort_by(|a, b| a.asset_id.cmp(&b.asset_id));
        Ok(list)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_user_model(
    state: tauri::State<'_, AppState>,
    asset_id: String,
) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if !is_valid_logical_asset_id(&asset_id) {
            return Err("invalid asset_id".to_string());
        }
        for ext in ["glb", "gltf", "obj", "fbx"] {
            let p = inner.user_assets_dir.join(format!("{asset_id}.{ext}"));
            if p.is_file() {
                std::fs::remove_file(&p).map_err(|e| format!("failed to delete model: {e}"))?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn load_settings_json(state: tauri::State<'_, AppState>) -> Result<Option<String>, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let path = inner.data_dir.join("settings.json");
        if !path.is_file() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(&path).map_err(|e| format!("failed to read settings: {e}"))?;
        Ok(Some(raw))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn save_settings_json(
    state: tauri::State<'_, AppState>,
    settings_json: String,
) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let val: serde_json::Value =
            serde_json::from_str(&settings_json).map_err(|e| format!("invalid settings JSON: {e}"))?;
        if !val.is_object() {
            return Err("settings JSON must be an object".to_string());
        }
        std::fs::create_dir_all(&inner.data_dir)
            .map_err(|e| format!("failed to create settings dir: {e}"))?;
        let dest = inner.data_dir.join("settings.json");
        let seq = TMP_UPLOAD_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = inner
            .data_dir
            .join(format!("settings.json.tmp.{}.{seq}", std::process::id()));
        std::fs::write(&tmp, serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?)
            .map_err(|e| format!("failed to write settings tmp: {e}"))?;
        if let Err(err) = std::fs::rename(&tmp, &dest) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("failed to rename settings file: {err}"));
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn import_hdri_bytes(
    state: tauri::State<'_, AppState>,
    request: Request<'_>,
) -> Result<String, String> {
    let bytes: Vec<u8> = match request.body() {
        InvokeBody::Raw(raw) => raw.clone(),
        InvokeBody::Json(_) => {
            return Err("expected raw binary upload body for import_hdri_bytes".to_string());
        }
    };
    let filename = header_str(&request, "x-file-name")
        .map(|s| decode_percent_ascii(&s))
        .ok_or_else(|| "missing x-file-name header".to_string())?;

    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if bytes.is_empty() || bytes.len() > MAX_IPC_UPLOAD_BYTES {
            return Err("uploaded HDRI must be 1 byte..=64 MiB".to_string());
        }
        let clean_name = filename.trim().to_string();
        let ext = Path::new(&clean_name)
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if ext != "hdr" {
            return Err("only Radiance .hdr files are supported".to_string());
        }
        let hdr = load_radiance_hdr(&bytes).map_err(|e| e.to_string())?;
        let mut engine_guard = lock_engine_recover(&inner.engine);
        let engine = ensure_engine(&mut engine_guard, &inner)?;
        engine
            .set_custom_hdri(hdr.width, hdr.height, &hdr.rgba32f)
            .map_err(|e| e.to_string())?;
        Ok(clean_name)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn collect_available_user_asset_ids(user_assets_dir: &Path) -> Vec<String> {
    let mut ids = Vec::new();
    let Ok(entries) = std::fs::read_dir(user_assets_dir) else {
        return ids;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "glb" | "gltf" | "obj" | "fbx") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            ids.push(sanitize_asset_id(stem));
        }
    }
    ids
}

fn sanitized_texture_asset_id(prefix: &str, filename: &str) -> String {
    let stem = Path::new(filename.trim())
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("custom");
    let raw = format!("{prefix}_{stem}");
    sanitize_asset_id(&raw)
}

#[tauri::command]
async fn import_gobo_png_bytes(
    state: tauri::State<'_, AppState>,
    request: Request<'_>,
) -> Result<String, String> {
    let bytes: Vec<u8> = match request.body() {
        InvokeBody::Raw(raw) => raw.clone(),
        InvokeBody::Json(_) => {
            return Err("expected raw binary upload body for import_gobo_png_bytes".to_string());
        }
    };
    let filename = header_str(&request, "x-file-name")
        .map(|s| decode_percent_ascii(&s))
        .unwrap_or_else(|| "custom_gobo.png".to_string());
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if bytes.is_empty() || bytes.len() > MAX_PNG_TEXTURE_BYTES {
            return Err("uploaded Gobo PNG must be 1 byte..=32 MiB".to_string());
        }
        let chain = Arc::new(build_gobo_mip_chain_from_png(&bytes).map_err(|e| e.to_string())?);
        if let Ok(mut cached) = inner.cached_custom_gobo.lock() {
            *cached = Some(Arc::clone(&chain));
        }
        let mut engine_guard = lock_engine_recover(&inner.engine);
        let engine = ensure_engine(&mut engine_guard, &inner)?;
        engine
            .set_custom_gobo_mips(&chain)
            .map_err(|e| e.to_string())?;
        Ok(sanitized_texture_asset_id("custom_gobo", &filename))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn clear_gobo_png(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if let Ok(mut cached) = inner.cached_custom_gobo.lock() {
            *cached = None;
        }
        let mut engine_guard = lock_engine_recover(&inner.engine);
        if let Some(ref mut engine) = *engine_guard {
            engine.clear_custom_gobo();
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn import_matcap_png_bytes(
    state: tauri::State<'_, AppState>,
    request: Request<'_>,
) -> Result<String, String> {
    let bytes: Vec<u8> = match request.body() {
        InvokeBody::Raw(raw) => raw.clone(),
        InvokeBody::Json(_) => {
            return Err("expected raw binary upload body for import_matcap_png_bytes".to_string());
        }
    };
    let filename = header_str(&request, "x-file-name")
        .map(|s| decode_percent_ascii(&s))
        .unwrap_or_else(|| "custom_matcap.png".to_string());
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if bytes.is_empty() || bytes.len() > MAX_PNG_TEXTURE_BYTES {
            return Err("uploaded MatCap PNG must be 1 byte..=32 MiB".to_string());
        }
        let chain = Arc::new(build_matcap_mip_chain_from_png(&bytes).map_err(|e| e.to_string())?);
        if let Ok(mut cached) = inner.cached_custom_matcap.lock() {
            *cached = Some(Arc::clone(&chain));
        }
        let mut engine_guard = lock_engine_recover(&inner.engine);
        let engine = ensure_engine(&mut engine_guard, &inner)?;
        engine
            .set_custom_matcap_mips(&chain)
            .map_err(|e| e.to_string())?;
        Ok(sanitized_texture_asset_id("custom_matcap", &filename))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RefPhotoLoadedDto {
    width: u32,
    height: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KeyFromPinsDto {
    azimuth_deg: f32,
    elevation_deg: f32,
}

#[tauri::command]
async fn load_ref_photo_rgba8(
    state: tauri::State<'_, AppState>,
    request: Request<'_>,
) -> Result<RefPhotoLoadedDto, String> {
    let bytes: Vec<u8> = match request.body() {
        InvokeBody::Raw(raw) => raw.clone(),
        InvokeBody::Json(_) => {
            return Err("expected raw binary upload body for load_ref_photo_rgba8".to_string());
        }
    };
    let width = header_str(&request, "x-ref-width")
        .and_then(|s| s.parse::<u32>().ok())
        .ok_or_else(|| "missing or invalid x-ref-width header".to_string())?;
    let height = header_str(&request, "x-ref-height")
        .and_then(|s| s.parse::<u32>().ok())
        .ok_or_else(|| "missing or invalid x-ref-height header".to_string())?;

    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if width == 0 || height == 0 || width > MAX_RENDER_DIM || height > MAX_RENDER_DIM {
            return Err(format!("reference photo dimensions {width}x{height} out of bounds"));
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| "reference photo byte size overflow".to_string())?;
        if bytes.is_empty() || bytes.len() > MAX_IPC_UPLOAD_BYTES || bytes.len() != expected {
            return Err("reference photo RGBA8 byte length mismatch".to_string());
        }

        let (gpu_w, gpu_h, gpu_rgba) = prepare_ref_photo_rgba8(width, height, &bytes)?;
        let (prev_w, prev_h, prev_rgba) = downscale_rgba8_max_dim(&gpu_rgba, gpu_w, gpu_h, 256)?;
        let gpu_arc = Arc::new(gpu_rgba);
        let prev_arc = Arc::new(prev_rgba);

        {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            engine
                .load_ref_photo_rgba8(gpu_w, gpu_h, &gpu_arc)
                .map_err(|e| e.to_string())?;
        }
        if let Ok(mut cached) = inner.cached_ref_photo.lock() {
            *cached = Some(CachedRefPhoto {
                width: gpu_w,
                height: gpu_h,
                rgba8: gpu_arc,
                preview_w: prev_w,
                preview_h: prev_h,
                preview_rgba8: prev_arc,
            });
        }
        Ok(RefPhotoLoadedDto {
            width: gpu_w,
            height: gpu_h,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn clear_ref_photo(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if let Ok(mut cached) = inner.cached_ref_photo.lock() {
            *cached = None;
        }
        let mut engine_guard = lock_engine_recover(&inner.engine);
        if let Some(ref mut engine) = *engine_guard {
            engine.clear_ref_photo();
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn analyze_ref_photo_lighting(
    state: tauri::State<'_, AppState>,
) -> Result<RefLightAnalysis, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let (pw, ph, preview) = {
            let guard = inner
                .cached_ref_photo
                .lock()
                .map_err(|_| "ref photo cache lock poisoned".to_string())?;
            let Some(ref cached) = *guard else {
                return Err("no reference photo loaded".to_string());
            };
            (cached.preview_w, cached.preview_h, Arc::clone(&cached.preview_rgba8))
        };
        analyze_ref_photo_lighting_and_value(&preview, pw, ph).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn estimate_key_from_ref_pins(
    state: tauri::State<'_, AppState>,
    state_json: String,
    highlight_u: f32,
    highlight_v: f32,
    shadow_u: f32,
    shadow_v: f32,
    is_rim: bool,
) -> Result<KeyFromPinsDto, String> {
    if !highlight_u.is_finite()
        || !highlight_v.is_finite()
        || !shadow_u.is_finite()
        || !shadow_v.is_finite()
    {
        return Err("pin coordinates must be finite".to_string());
    }
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = parse_state_cached(&inner, &state_json)?;
        let est = estimate_key_direction_from_pins(
            [highlight_u, highlight_v],
            [shadow_u, shadow_v],
            parsed.camera.yaw_deg,
            parsed.camera.pitch_deg,
            parsed.camera.flip_h,
            is_rim,
        );
        Ok(KeyFromPinsDto {
            azimuth_deg: est.azimuth_deg,
            elevation_deg: est.elevation_deg,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn clear_matcap_png(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if let Ok(mut cached) = inner.cached_custom_matcap.lock() {
            *cached = None;
        }
        let mut engine_guard = lock_engine_recover(&inner.engine);
        if let Some(ref mut engine) = *engine_guard {
            engine.clear_custom_matcap();
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn parse_png_state_bytes(
    state: tauri::State<'_, AppState>,
    request: Request<'_>,
) -> Result<Option<String>, String> {
    let bytes: Vec<u8> = match request.body() {
        InvokeBody::Raw(raw) => raw.clone(),
        InvokeBody::Json(_) => {
            return Err("expected raw binary upload body for parse_png_state_bytes".to_string());
        }
    };
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if bytes.is_empty() || bytes.len() > MAX_PNG_TEXTURE_BYTES {
            return Err("PNG file must be 1 byte..=32 MiB".to_string());
        }
        let avail_ids = collect_available_user_asset_ids(&inner.user_assets_dir);
        let Some(restored) = parse_png_heliodon_state_with_fallback(&bytes, &avail_ids) else {
            return Ok(None);
        };
        serde_json::to_string(&restored)
            .map(Some)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_presets(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let presets = inner.preset_store.list_presets().map_err(|e| e.to_string())?;
        serde_json::to_string(&presets).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn save_preset_atomic(
    state: tauri::State<'_, AppState>,
    name: String,
    category: String,
    state_json: String,
) -> Result<String, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let parsed_state = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
        let parsed_category: PresetCategory =
            serde_json::from_str(&format!("\"{category}\"")).unwrap_or(PresetCategory::Custom);
        let preset = PresetFile::from_state(
            name,
            parsed_category,
            PresetSourceApp::DesktopPc,
            &parsed_state,
        )
        .map_err(|e| e.to_string())?;
        let id = preset.id.clone();
        inner
            .preset_store
            .save_atomic(&preset)
            .map_err(|e| e.to_string())?;
        Ok(id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn load_preset(
    state: tauri::State<'_, AppState>,
    preset_id: String,
) -> Result<String, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let preset = inner
            .preset_store
            .load(&preset_id)
            .map_err(|e| e.to_string())?;
        serde_json::to_string(&preset).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_preset(
    state: tauri::State<'_, AppState>,
    preset_id: String,
) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        inner
            .preset_store
            .delete(&preset_id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_hand_pose_param(
    state_json: String,
    param: String,
    value: f32,
    finger: Option<u8>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
        let finger_enum = match finger {
            Some(f) => Some(
                HandFinger::from_u8(f)
                    .ok_or_else(|| format!("invalid hand finger index {f}"))?,
            ),
            None => None,
        };
        parsed
            .asset
            .hand_pose
            .set_param(&param, value, finger_enum)
            .map_err(|e| e.to_string())?;
        parsed.to_json_string().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn apply_hand_preset(state_json: String, preset_id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
        parsed
            .asset
            .hand_pose
            .apply_preset(&preset_id)
            .map_err(|e| e.to_string())?;
        parsed.to_json_string().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn reset_hand_pose(state_json: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
        parsed.asset.hand_pose.reset_keeping_handedness();
        parsed.to_json_string().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ThumbIkDragResponse {
    state_json: String,
    tip_screen: [f32; 2],
    target_screen: [f32; 2],
    tip_view_depth: f32,
    snapped_finger: Option<u8>,
    reach_error: f32,
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn solve_thumb_ik_drag(
    state: tauri::State<'_, AppState>,
    state_json: String,
    cursor_x: f32,
    cursor_y: f32,
    view_w: f32,
    view_h: f32,
    shift_held: bool,
    depth_offset: f32,
    anchor_depth: Option<f32>,
) -> Result<Option<ThumbIkDragResponse>, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let mut parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
        let slot_actions = sync_slots_if_needed(&inner, &parsed)?;
        if !slot_actions.is_empty() {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            apply_synced_slots(&inner, engine, slot_actions)?;
        }
        let Some((_, skel)) = active_hand_rig_and_asset(&inner, &parsed) else {
            return Ok(None);
        };
        let info = solve_thumb_ik_screen_drag(
            &skel,
            &mut parsed,
            cursor_x,
            cursor_y,
            view_w,
            view_h,
            shift_held,
            depth_offset,
            anchor_depth,
        );
        let out_json = parsed.to_json_string().map_err(|e| e.to_string())?;
        Ok(Some(ThumbIkDragResponse {
            state_json: out_json,
            tip_screen: info.tip_screen,
            target_screen: info.target_screen,
            tip_view_depth: info.tip_view_depth,
            snapped_finger: info.snapped_finger,
            reach_error: info.reach_error,
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn native_hand_projected_bones(
    state: tauri::State<'_, AppState>,
    state_json: String,
    view_w: f32,
    view_h: f32,
) -> Result<Vec<ProjectedFingerCapsule>, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = parse_state_cached(&inner, &state_json)?;
        let slot_actions = sync_slots_if_needed(&inner, &parsed)?;
        if !slot_actions.is_empty() {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            apply_synced_slots(&inner, engine, slot_actions)?;
        }
        let Some(eval) = evaluate_hand_cached(&inner, &parsed) else {
            return Ok(Vec::new());
        };
        Ok(project_hand_finger_capsules(&eval, &parsed, view_w, view_h))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TransformDragDto {
    axis: i32,
    changed: bool,
    state_json: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AtelierBridgeEventDto {
    state_json: String,
    source_app: SourceApp,
    revision: u64,
}

#[tauri::command]
async fn load_slot_builtin_asset(
    state: tauri::State<'_, AppState>,
    slot_idx: u32,
    asset_id: String,
) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let s_idx = slot_idx as usize;
        if s_idx >= MAX_SCENE_SLOTS {
            return Err(format!("slot_idx {slot_idx} out of bounds"));
        }
        if !is_valid_logical_asset_id(&asset_id) {
            return Err(format!("invalid logical asset_id '{asset_id}'"));
        }
        let (mesh_arc, rig_map, hand_rig) = load_asset_fast(&inner, &asset_id)?;
        let mut engine_guard = lock_engine_recover(&inner.engine);
        let engine = ensure_engine(&mut engine_guard, &inner)?;
        engine
            .set_slot_mesh_shared(s_idx, Arc::clone(&mesh_arc))
            .map_err(|e| e.to_string())?;
        engine.set_slot_hand_rig(s_idx, hand_rig.clone());
        store_slot_loaded_rigs(&inner, s_idx, &mesh_arc, rig_map, hand_rig, &asset_id, None);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn load_slot_custom_model_path(
    state: tauri::State<'_, AppState>,
    slot_idx: u32,
    path: String,
    optimize_enabled: Option<bool>,
    max_tris: Option<usize>,
) -> Result<ImportedMeshSummaryDto, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let s_idx = slot_idx as usize;
        if s_idx >= MAX_SCENE_SLOTS {
            return Err(format!("slot_idx {slot_idx} out of bounds"));
        }
        let verified_path = validate_local_mesh_path(&path)?;
        let budget = MeshOptimizationBudget {
            enabled: optimize_enabled.unwrap_or(true),
            max_tris: max_tris.unwrap_or(45_000).clamp(1_000, 500_000),
            ..Default::default()
        };
        let loaded = import_mesh_from_file_with_budget(&verified_path, None, None, budget)
            .map_err(|e| e.to_string())?;
        if let Ok(mut rep) = inner.last_mesh_report.lock() {
            *rep = loaded.optimization;
        }
        let vertex_count = loaded.mesh.vertices.len();
        let index_count = loaded.mesh.indices.len();
        let optimization_report = loaded.optimization;
        let mesh_arc = Arc::new(loaded.mesh);
        let rig_map = loaded.rig_map;
        let hand_rig = loaded.hand_rig.map(Arc::new);
        let loaded_id = mesh_arc.asset_id.clone();

        let mut engine_guard = lock_engine_recover(&inner.engine);
        let engine = ensure_engine(&mut engine_guard, &inner)?;
        engine
            .set_slot_mesh_shared(s_idx, Arc::clone(&mesh_arc))
            .map_err(|e| e.to_string())?;
        engine.set_slot_hand_rig(s_idx, hand_rig.clone());
        store_slot_loaded_rigs(
            &inner,
            s_idx,
            &mesh_arc,
            rig_map,
            hand_rig,
            &loaded_id,
            Some(verified_path),
        );
        Ok(ImportedMeshSummaryDto {
            asset_id: loaded_id,
            vertex_count,
            index_count,
            optimization_report,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn clear_slot(state: tauri::State<'_, AppState>, slot_idx: u32) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let s_idx = slot_idx as usize;
        if s_idx >= MAX_SCENE_SLOTS {
            return Err(format!("slot_idx {slot_idx} out of bounds"));
        }
        let mut engine_guard = lock_engine_recover(&inner.engine);
        if let Some(ref mut engine) = *engine_guard {
            engine.clear_slot_mesh(s_idx);
        }
        clear_slot_cache(&inner, s_idx);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command(rename_all = "camelCase")]
async fn pick_scene_slot(
    state: tauri::State<'_, AppState>,
    state_json: String,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
) -> Result<i32, String> {
    if !x_logical.is_finite() || !y_logical.is_finite() || !view_w.is_finite() || !view_h.is_finite() {
        return Err("non-finite coordinates in pick_scene_slot".to_string());
    }
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = parse_state_cached(&inner, &state_json)?;
        let slot_actions = sync_slots_if_needed(&inner, &parsed)?;
        if !slot_actions.is_empty() {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            apply_synced_slots(&inner, engine, slot_actions)?;
        }
        let slot_meshes_guard = inner
            .slot_meshes
            .lock()
            .map_err(|_| "slot meshes lock poisoned".to_string())?;
        let slot_rigs_guard = inner
            .slot_hand_rigs
            .lock()
            .map_err(|_| "slot hand rigs lock poisoned".to_string())?;
        let mesh_refs: [Option<&FormMesh>; MAX_SCENE_SLOTS] =
            std::array::from_fn(|i| slot_meshes_guard[i].as_deref());
        let slot_worlds =
            FormCoreEngine::resolve_slot_world_matrices_from_rigs(&parsed, &slot_rigs_guard);
        let picked = pick_scene_slot_core(
            x_logical,
            y_logical,
            view_w,
            view_h,
            &parsed,
            &mesh_refs,
            &slot_worlds,
        );
        Ok(picked.map(|s| s as i32).unwrap_or(-1))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn transform_drag_begin(
    state: tauri::State<'_, AppState>,
    state_json: String,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
) -> Result<TransformDragDto, String> {
    if !x_logical.is_finite() || !y_logical.is_finite() || !view_w.is_finite() || !view_h.is_finite() {
        return Err("non-finite coordinates in transform_drag_begin".to_string());
    }
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = parse_state_cached(&inner, &state_json)?;
        let mut ctrl = StateController::new((*parsed).clone());
        let slot_rigs_guard = inner
            .slot_hand_rigs
            .lock()
            .map_err(|_| "slot hand rigs lock poisoned".to_string())?;
        let slot_worlds =
            FormCoreEngine::resolve_slot_world_matrices_from_rigs(ctrl.state(), &slot_rigs_guard);
        let mut g = inner
            .gizmo
            .lock()
            .map_err(|_| "gizmo lock poisoned".to_string())?;
        let axis = g.begin_transform_drag_in_slots(
            &mut ctrl,
            x_logical,
            y_logical,
            view_w,
            view_h,
            &slot_worlds,
        );
        let axis_u8 = axis.map(|a| a as u8);
        if let Ok(mut guard) = inner.active_transform_axis.lock() {
            *guard = axis_u8;
        }
        Ok(TransformDragDto {
            axis: axis.map(|a| a as i32).unwrap_or(-1),
            changed: axis.is_some(),
            state_json: None,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn transform_drag_move(
    state: tauri::State<'_, AppState>,
    state_json: String,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
    shift_held: bool,
) -> Result<TransformDragDto, String> {
    if !x_logical.is_finite() || !y_logical.is_finite() || !view_w.is_finite() || !view_h.is_finite() {
        return Err("non-finite coordinates in transform_drag_move".to_string());
    }
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = parse_state_cached(&inner, &state_json)?;
        let mut ctrl = StateController::new((*parsed).clone());
        let slot_rigs_guard = inner
            .slot_hand_rigs
            .lock()
            .map_err(|_| "slot hand rigs lock poisoned".to_string())?;
        let slot_worlds =
            FormCoreEngine::resolve_slot_world_matrices_from_rigs(ctrl.state(), &slot_rigs_guard);
        let mut g = inner
            .gizmo
            .lock()
            .map_err(|_| "gizmo lock poisoned".to_string())?;
        let changed = g.update_transform_drag_in_slots(
            &mut ctrl,
            x_logical,
            y_logical,
            view_w,
            view_h,
            &slot_worlds,
            shift_held,
        );
        let axis = g.active_transform_axis().map(|a| a as i32).unwrap_or(-1);
        let next_json = if changed {
            Some(ctrl.export_json().map_err(|e| e.to_string())?)
        } else {
            None
        };
        Ok(TransformDragDto {
            axis,
            changed,
            state_json: next_json,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn transform_drag_end(
    state: tauri::State<'_, AppState>,
    state_json: String,
) -> Result<TransformDragDto, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = parse_state_cached(&inner, &state_json)?;
        let mut ctrl = StateController::new((*parsed).clone());
        let mut g = inner
            .gizmo
            .lock()
            .map_err(|_| "gizmo lock poisoned".to_string())?;
        let committed = g.end_transform_drag(&mut ctrl);
        if let Ok(mut guard) = inner.active_transform_axis.lock() {
            *guard = None;
        }
        Ok(TransformDragDto {
            axis: -1,
            changed: committed,
            state_json: None,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn save_custom_hand_pose(
    state: tauri::State<'_, AppState>,
    name: String,
    hand_pose_json: String,
) -> Result<CustomHandPoseFile, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let pose: HandPoseState =
            serde_json::from_str(&hand_pose_json).map_err(|e| e.to_string())?;
        inner
            .hand_pose_store
            .save_atomic(&name, &pose)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_custom_hand_poses(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<CustomHandPoseFile>, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        inner.hand_pose_store.list().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_custom_hand_pose(
    state: tauri::State<'_, AppState>,
    pose_id: String,
) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        inner
            .hand_pose_store
            .delete(&pose_id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_atelier_bridge_enabled(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    inner.bridge_enabled.store(enabled, Ordering::SeqCst);
    if enabled && !inner.bridge_watcher_started.swap(true, Ordering::SeqCst) {
        let app_handle = app.clone();
        let watcher_inner = Arc::clone(&inner);
        std::thread::Builder::new()
            .name("atelier-bridge-watcher".into())
            .spawn(move || {
                #[cfg(target_os = "windows")]
                let dir_watch = win32::DirectoryChangeWatcher::new(&watcher_inner.data_dir);
                let mut last_meta: Option<(Option<std::time::SystemTime>, u64)> = None;
                loop {
                    if !watcher_inner.bridge_enabled.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        continue;
                    }
                    #[cfg(target_os = "windows")]
                    let signaled = if let Some(ref w) = dir_watch {
                        w.wait_changed(250)
                    } else {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        true
                    };
                    #[cfg(not(target_os = "windows"))]
                    let signaled = {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        true
                    };
                    let session_path = watcher_inner.data_dir.join("session.json");
                    let cur_meta = std::fs::metadata(&session_path)
                        .ok()
                        .map(|m| (m.modified().ok(), m.len()));
                    if !signaled && cur_meta == last_meta {
                        continue;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    if !watcher_inner.bridge_enabled.load(Ordering::Relaxed) {
                        continue;
                    }
                    last_meta = std::fs::metadata(&session_path)
                        .ok()
                        .map(|m| (m.modified().ok(), m.len()));
                    let maybe_remote = watcher_inner
                        .session_sync
                        .lock()
                        .ok()
                        .and_then(|mut g| g.poll_if_newer().ok().flatten());
                    if let Some(remote) = maybe_remote {
                        if let Ok(json) = remote.to_json_string() {
                            let _ = app_handle.emit(
                                "atelier-bridge-sync",
                                AtelierBridgeEventDto {
                                    state_json: json,
                                    source_app: remote.sync_meta.source_app,
                                    revision: remote.sync_meta.revision,
                                },
                            );
                        }
                    }
                }
            })
            .map_err(|e| format!("failed to spawn atelier bridge watcher: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
async fn poll_session_sync(state: tauri::State<'_, AppState>) -> Result<Option<String>, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let res = {
            let mut sync_guard = inner
                .session_sync
                .lock()
                .map_err(|_| "session sync lock poisoned".to_string())?;
            sync_guard.poll_if_newer().map_err(|e| e.to_string())?
        };
        match res {
            Some(updated) => Ok(Some(updated.to_json_string().map_err(|e| e.to_string())?)),
            None => Ok(None),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn write_session_sync(
    state: tauri::State<'_, AppState>,
    state_json: String,
) -> Result<String, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let mut parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
        {
            let mut sync_guard = inner
                .session_sync
                .lock()
                .map_err(|_| "session sync lock poisoned".to_string())?;
            sync_guard
                .write_state(&mut parsed)
                .map_err(|e| e.to_string())?;
        }
        parsed.to_json_string().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(all(not(debug_assertions), not(test)))]
const _: () = assert!(
    !tauri::is_dev(),
    "Release builds must enable Tauri's `custom-protocol` feature (use `pnpm --dir apps/desktop tauri build --no-bundle`, not plain `cargo build --release`)."
);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            render_native_preview_rgba8,
            set_render_quality,
            trim_idle_memory,
            select_asset,
            export_png_bytes,
            copy_png_to_clipboard,
            export_contact_sheet_png_bytes,
            copy_contact_sheet_to_clipboard,
            import_gobo_png_bytes,
            clear_gobo_png,
            import_matcap_png_bytes,
            clear_matcap_png,
            load_ref_photo_rgba8,
            clear_ref_photo,
            analyze_ref_photo_lighting,
            estimate_key_from_ref_pins,
            parse_png_state_bytes,
            set_always_on_top,
            set_compact_mode,
            set_window_opacity,
            start_window_drag,
            native_gizmo_pointer_move,
            native_gizmo_pointer_down,
            native_gizmo_pointer_up,
            native_gizmo_pointer_enter,
            native_gizmo_pointer_leave,
            native_gizmo_projected_points,
            native_viewport_overlays,
            native_gizmo_scroll_intensity,
            native_gizmo_place_highlight,
            native_gizmo_tick_fade,
            import_mesh_binary,
            import_mesh_bytes,
            get_last_mesh_report,
            list_user_models,
            delete_user_model,
            load_settings_json,
            save_settings_json,
            import_hdri_bytes,
            load_asset_binary,
            list_presets,
            save_preset_atomic,
            load_preset,
            delete_preset,
            poll_session_sync,
            write_session_sync,
            set_hand_pose_param,
            apply_hand_preset,
            reset_hand_pose,
            native_hand_projected_bones,
            solve_thumb_ik_drag,
            load_slot_builtin_asset,
            load_slot_custom_model_path,
            clear_slot,
            pick_scene_slot,
            transform_drag_begin,
            transform_drag_move,
            transform_drag_end,
            save_custom_hand_pose,
            list_custom_hand_poses,
            delete_custom_hand_pose,
            set_atelier_bridge_enabled,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Heliodon Studio");
}

#[cfg(test)]
mod tests {
    use super::*;
    use formcore::state::{PerspectiveGridMode, RefViewMode};

    #[test]
    fn test_cached_ref_photo_survives_engine_reinit_and_export_stays_clean() {
        let app_state = AppState::new();
        let inner = Arc::clone(&app_state.0);

        let mut cyan = Vec::with_capacity(64 * 64 * 4);
        for _ in 0..(64 * 64) {
            cyan.extend_from_slice(&[20, 220, 240, 255]);
        }
        {
            let mut cached = inner.cached_ref_photo.lock().unwrap();
            *cached = Some(CachedRefPhoto {
                width: 64,
                height: 64,
                rgba8: Arc::new(cyan.clone()),
                preview_w: 64,
                preview_h: 64,
                preview_rgba8: Arc::new(cyan),
            });
        }

        {
            let mut eng_guard = lock_engine_recover(&inner.engine);
            let eng = ensure_engine(&mut eng_guard, &inner).expect("engine init");
            assert!(eng.has_ref_photo(), "cached ref photo must upload on init");
            *eng_guard = None;
        }
        {
            let mut eng_guard = lock_engine_recover(&inner.engine);
            let eng = ensure_engine(&mut eng_guard, &inner).expect("engine re-init");
            assert!(eng.has_ref_photo(), "cached ref photo must survive engine drop/re-init");
        }

        let mut st = HeliodonState::default();
        st.reference.view_mode = RefViewMode::Diptych;
        st.reference.split_pos = 0.5;
        st.guides.loomis_guides_enabled = true;
        st.guides.perspective_grid_mode = PerspectiveGridMode::Grid2p;
        let state_json = st.to_json_string().unwrap();

        let png_trans = render_png_internal(&inner, &state_json, 160, 160, true).unwrap();
        let (wt, ht, buf_t) = formcore::decode_ref_photo_png(&png_trans).unwrap();
        assert_eq!((wt, ht), (160, 160));
        assert_eq!(&buf_t[0..4], &[0, 0, 0, 0], "transparent export corner must have alpha=0");
        let center_idx = ((80 * 160 + 80) * 4) as usize;
        assert_eq!(buf_t[center_idx + 3], 255, "transparent export must center 3D sphere");

        let png_opaque = render_png_internal(&inner, &state_json, 160, 160, false).unwrap();
        let (wo, ho, buf_o) = formcore::decode_ref_photo_png(&png_opaque).unwrap();
        assert_eq!((wo, ho), (160, 160));
        assert!(buf_o[2] < 45, "opaque export corner must not leak cyan ref photo: {:?}", &buf_o[0..4]);
    }

    #[test]
    fn test_ref_analysis_and_pin_flip_h_no_double_mirror() {
        let mut img = Vec::with_capacity(64 * 64 * 4);
        for y in 0..64 {
            for _x in 0..64 {
                let rgb = if y < 32 { [240, 210, 180] } else { [36, 46, 72] };
                img.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
        let analysis = analyze_ref_photo_lighting_and_value(&img, 64, 64).unwrap();
        assert!(analysis.confidence >= 0.25);

        let front = estimate_key_direction_from_pins([0.75, 0.35], [0.25, 0.65], 0.0, 0.0, false, false);
        let flipped = estimate_key_direction_from_pins([0.75, 0.35], [0.25, 0.65], 0.0, 0.0, true, false);
        assert!(front.azimuth_deg > 10.0);
        assert!(flipped.azimuth_deg < -10.0, "raw UV + flip_h=true must mirror azimuth once, got {}", flipped.azimuth_deg);
    }

    #[test]
    fn test_render_loomis_calibration_models() {
        let app_state = AppState::new();
        let inner = Arc::clone(&app_state.0);
        let dump_dir = std::env::var_os("HELIODON_DUMP_LOOMIS_DIR").map(PathBuf::from);
        if let Some(ref dir) = dump_dir {
            let _ = std::fs::create_dir_all(dir);
        }

        let mut eng_guard = lock_engine_recover(&inner.engine);
        let eng = ensure_engine(&mut eng_guard, &inner).expect("headless GPU engine");

        for asset_id in ["model1", "model2", "model3", "model4", "model5", "proc_sphere"] {
            let (mesh, _, _) = load_asset_fast(&inner, asset_id).expect("load asset");
            eng.set_mesh_shared(mesh).expect("upload mesh");

            let mut st = HeliodonState::default();
            st.asset.asset_id = asset_id.to_string();
            st.camera.yaw_deg = 22.0;
            st.camera.pitch_deg = 6.0;
            st.camera.distance = 3.2;
            st.guides.loomis_guides_enabled = true;
            st.guides.perspective_grid_mode = PerspectiveGridMode::Grid2p;

            let mut base_st = st.clone();
            base_st.guides.loomis_guides_enabled = false;
            base_st.guides.perspective_grid_mode = PerspectiveGridMode::Off;

            let base_f = eng.render_to_rgba8(&base_st, 384, 384, false).unwrap();
            let guide_f = eng.render_to_rgba8(&st, 384, 384, false).unwrap();
            let diff_px = base_f
                .rgba8
                .chunks_exact(4)
                .zip(guide_f.rgba8.chunks_exact(4))
                .filter(|(a, b)| {
                    (a[0] as i32 - b[0] as i32).abs() > 8
                        || (a[1] as i32 - b[1] as i32).abs() > 8
                        || (a[2] as i32 - b[2] as i32).abs() > 8
                })
                .count();
            assert!(diff_px >= 120, "{asset_id} must render Loomis+Grid pixels, got {diff_px}");

            if let Some(ref dir) = dump_dir {
                let png_bytes = formcore::encode_rgba8_png(guide_f.width, guide_f.height, &guide_f.rgba8).unwrap();
                std::fs::write(dir.join(format!("loomis_{asset_id}.png")), png_bytes).unwrap();
                if asset_id == "model4" {
                    let mut st_front = st.clone();
                    st_front.camera.yaw_deg = -68.0;
                    let front_f = eng.render_to_rgba8(&st_front, 384, 384, false).unwrap();
                    let front_png = formcore::encode_rgba8_png(front_f.width, front_f.height, &front_f.rgba8).unwrap();
                    std::fs::write(dir.join("loomis_model4_front34.png"), front_png).unwrap();
                }
            }
        }
    }

    #[test]
    fn test_wave2_multi_slot_cache_survives_engine_reinit_and_hand_pose_store() {
        let app_state = AppState::new();
        let inner = Arc::clone(&app_state.0);

        let (head_mesh, _, _) = load_asset_fast(&inner, "model1").unwrap();
        let (hand_mesh, _, hand_rig) = load_asset_fast(&inner, "hand_right").unwrap();
        let (cup_mesh, _, _) = load_asset_fast(&inner, "prop_cup").unwrap();
        assert!(hand_rig.is_some());

        store_slot_loaded_rigs(&inner, 0, &head_mesh, None, None, "model1", None);
        store_slot_loaded_rigs(&inner, 1, &hand_mesh, None, hand_rig, "hand_right", None);
        store_slot_loaded_rigs(&inner, 2, &cup_mesh, None, None, "prop_cup", None);

        {
            let mut eng_guard = lock_engine_recover(&inner.engine);
            let eng = ensure_engine(&mut eng_guard, &inner).expect("engine init");
            assert_eq!(eng.slot_cpu_mesh(0).unwrap().asset_id, "model1");
            assert_eq!(eng.slot_cpu_mesh(1).unwrap().asset_id, "hand_right");
            assert_eq!(eng.slot_cpu_mesh(2).unwrap().asset_id, "prop_cup");
            *eng_guard = None;
        }
        {
            let mut eng_guard = lock_engine_recover(&inner.engine);
            let eng = ensure_engine(&mut eng_guard, &inner).expect("engine re-init");
            assert_eq!(eng.slot_cpu_mesh(1).unwrap().asset_id, "hand_right");
            assert_eq!(eng.slot_cpu_mesh(2).unwrap().asset_id, "prop_cup");
        }

        // Custom hand pose store roundtrip in isolated temp dir
        let tmp = std::env::temp_dir().join(format!("heliodon_tauri_pose_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let store = HandPoseStore::new(&tmp);
        let mut pose = HandPoseState::default();
        pose.apply_preset("pinch").unwrap();
        let saved = store.save_atomic("Grip Study", &pose).unwrap();
        let listed = store.list().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, saved.id);
        store.delete(&saved.id).unwrap();
        assert!(store.list().unwrap().is_empty());

        // Atelier Bridge loop-free desktop_pc <-> krita_docker sync with atomic rename
        let mut pc_sync = SessionSync::new(&tmp, SourceApp::DesktopPc);
        let mut krita_sync = SessionSync::new(&tmp, SourceApp::KritaDocker);
        let mut st = HeliodonState::default();
        st.lighting.exposure_ev = 0.9;
        pc_sync.write_state(&mut st).unwrap();
        assert!(pc_sync.poll_if_newer().unwrap().is_none());
        let remote_for_krita = krita_sync.poll_if_newer().unwrap().unwrap();
        assert_eq!(remote_for_krita.sync_meta.source_app, SourceApp::DesktopPc);

        let mut krita_out = remote_for_krita;
        krita_out.lighting.exposure_ev = -0.4;
        krita_sync.write_state(&mut krita_out).unwrap();
        let remote_for_pc = pc_sync.poll_if_newer().unwrap().unwrap();
        assert_eq!(remote_for_pc.sync_meta.source_app, SourceApp::KritaDocker);
        assert!((remote_for_pc.lighting.exposure_ev + 0.4).abs() < 1e-5);
        assert!(pc_sync.poll_if_newer().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
