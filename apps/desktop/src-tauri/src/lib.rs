//! Heliodon Studio Tauri v2 backend — non-blocking typed IPC around `formcore` + `formcore-io`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static TMP_UPLOAD_SEQ: AtomicU64 = AtomicU64::new(1);

use formcore::procedural::generate_procedural;
use formcore::state::{is_valid_logical_asset_id, sanitize_asset_id, spherical_to_dir, SourceApp};
use formcore::storage::{
    default_heliodon_data_dir, PresetCategory, PresetFile, PresetSourceApp, PresetStore,
    SessionSync,
};
use formcore::uniforms::GizmoUniforms;
use formcore::{
    encode_rgba8_png, FormCoreEngine, FormMesh, GizmoController, HeadlessConfig, HeliodonState,
    StateController, SurfaceTargetProfile,
};
use formcore_io::{
    import_mesh_from_file_with_budget, load_asset_from_manifest, load_radiance_hdr, AssetManifest,
    MeshOptimizationBudget, MeshOptimizationReport,
};
use serde::Serialize;
use tauri::ipc::Response;

const MAX_RENDER_DIM: u32 = 4096;
const DEFAULT_SHADOW_MAP_SIZE: u32 = 1024;
const MAX_IMPORT_MESH_BYTES: u64 = 256 * 1024 * 1024;
const MAX_IPC_UPLOAD_BYTES: usize = 64 * 1024 * 1024;

#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::c_void;
    use std::ptr;

    const GMEM_MOVEABLE: u32 = 0x0002;
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_LAYERED: isize = 0x0008_0000;
    const LWA_ALPHA: u32 = 0x0000_0002;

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

struct InnerState {
    engine: Mutex<Option<FormCoreEngine>>,
    current_asset_id: Mutex<String>,
    cached_mesh: Mutex<Arc<FormMesh>>,
    gizmo: Mutex<GizmoController>,
    last_mesh_report: Mutex<Option<MeshOptimizationReport>>,
    window_opacity: Mutex<f32>,
    msaa_enabled: Mutex<bool>,
    shadow_map_size: Mutex<u32>,
    data_dir: PathBuf,
    preset_store: PresetStore,
    session_sync: Mutex<SessionSync>,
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
            cached_mesh: Mutex::new(default_mesh),
            gizmo: Mutex::new(GizmoController::default()),
            last_mesh_report: Mutex::new(None),
            window_opacity: Mutex::new(1.0),
            msaa_enabled: Mutex::new(true),
            shadow_map_size: Mutex::new(DEFAULT_SHADOW_MAP_SIZE),
            preset_store: PresetStore::new(&data_dir),
            session_sync: Mutex::new(SessionSync::new(&data_dir, SourceApp::DesktopPc)),
            data_dir,
            manifest,
            user_assets_dir,
        }))
    }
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
        if let Ok(cached) = inner.cached_mesh.lock() {
            if !cached.vertices.is_empty() && !cached.indices.is_empty() {
                let _ = engine.set_mesh_shared(Arc::clone(&cached));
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

fn sync_mesh_if_needed(inner: &InnerState, parsed: &HeliodonState) -> Result<Option<Arc<FormMesh>>, String> {
    let needs_asset_load = {
        let cur = inner
            .current_asset_id
            .lock()
            .map_err(|_| "asset state lock poisoned".to_string())?;
        *cur != parsed.asset.asset_id
    };
    if !needs_asset_load || !is_valid_logical_asset_id(&parsed.asset.asset_id) {
        return Ok(None);
    }
    let loaded = load_asset_from_manifest(&inner.manifest, &parsed.asset.asset_id, &inner.user_assets_dir)
        .map_err(|e| e.to_string())?;
    Ok(Some(Arc::new(loaded.mesh)))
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
        let parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
        let clean_dpr = dpr.filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1.0).clamp(1.0, 4.0);

        let loaded_mesh = sync_mesh_if_needed(&inner, &parsed)?;
        let gizmo_pair: Option<(GizmoUniforms, GizmoUniforms)> = if parsed.ui.gizmos_visible {
            let g = inner.gizmo.lock().map_err(|_| "gizmo lock poisoned".to_string())?;
            Some((
                g.build_gizmo_uniforms(&parsed, 0),
                g.build_gizmo_uniforms(&parsed, 1),
            ))
        } else {
            None
        };

        let rendered = {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            let max_dim = MAX_RENDER_DIM.min(engine.max_texture_dimension_2d()).max(64);
            let w = width.clamp(64, max_dim);
            let h = height.clamp(64, max_dim);
            if let Some(mesh) = loaded_mesh {
                engine.set_mesh_shared(Arc::clone(&mesh)).map_err(|e| e.to_string())?;
                if let Ok(mut cached) = inner.cached_mesh.lock() {
                    *cached = mesh;
                }
                if let Ok(mut cur) = inner.current_asset_id.lock() {
                    *cur = parsed.asset.asset_id.clone();
                }
            }
            engine
                .render_full_to_rgba8(
                    &parsed,
                    None,
                    gizmo_pair.as_ref().map(|(f, b)| (f, b)),
                    w,
                    h,
                    clean_dpr,
                    false,
                )
                .map_err(|e| e.to_string())?
        };

        let mut payload = Vec::with_capacity(8 + rendered.rgba8.len());
        payload.extend_from_slice(&rendered.width.to_le_bytes());
        payload.extend_from_slice(&rendered.height.to_le_bytes());
        payload.extend_from_slice(&rendered.rgba8);
        Ok(Response::new(payload))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_render_quality(
    state: tauri::State<'_, AppState>,
    msaa_enabled: bool,
) -> Result<(), String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let changed = {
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
        if changed {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            *engine_guard = None;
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
    let loaded_mesh = sync_mesh_if_needed(inner, &parsed)?;

    let mut engine_guard = lock_engine_recover(&inner.engine);
    let engine = ensure_engine(&mut engine_guard, inner)?;
    let max_dim = MAX_RENDER_DIM.min(engine.max_texture_dimension_2d()).max(64);
    let w = width.clamp(64, max_dim);
    let h = height.clamp(64, max_dim);
    if let Some(mesh) = loaded_mesh {
        engine.set_mesh_shared(Arc::clone(&mesh)).map_err(|e| e.to_string())?;
        if let Ok(mut cached) = inner.cached_mesh.lock() {
            *cached = mesh;
        }
        if let Ok(mut cur) = inner.current_asset_id.lock() {
            *cur = parsed.asset.asset_id.clone();
        }
    }
    let rendered = engine
        .render_full_to_rgba8(&parsed, None, None, w, h, 1.0, transparent_bg)
        .map_err(|e| e.to_string())?;
    encode_rgba8_png(rendered.width, rendered.height, &rendered.rgba8).map_err(|e| e.to_string())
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
        window
            .set_size(tauri::LogicalSize::new(1280.0, 800.0))
            .map_err(|e| e.to_string())?;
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
    let parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
    let mut ctrl = StateController::new(parsed);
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
fn native_gizmo_pointer_down(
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
    let parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
    let mut ctrl = StateController::new(parsed);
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
}

#[tauri::command]
fn native_gizmo_pointer_enter(
    state: tauri::State<'_, AppState>,
    state_json: String,
    view_w: f32,
    view_h: f32,
) -> Result<GizmoActionResultDto, String> {
    let parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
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
    let parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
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
fn native_gizmo_pointer_up(
    state: tauri::State<'_, AppState>,
    state_json: String,
    view_w: f32,
    view_h: f32,
) -> Result<GizmoActionResultDto, String> {
    let parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
    let mut ctrl = StateController::new(parsed);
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
    let parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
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
    let parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
    let mut ctrl = StateController::new(parsed);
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
fn native_gizmo_place_highlight(
    state: tauri::State<'_, AppState>,
    state_json: String,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
) -> Result<GizmoActionResultDto, String> {
    let parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
    let mut ctrl = StateController::new(parsed);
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
}

#[tauri::command]
fn native_gizmo_tick_fade(
    state: tauri::State<'_, AppState>,
    state_json: String,
    dt_ms: f32,
) -> Result<bool, String> {
    let parsed = HeliodonState::from_json_str(&state_json).map_err(|e| e.to_string())?;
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
        if let Ok(mut cached) = inner.cached_mesh.lock() {
            *cached = Arc::clone(&mesh_arc);
        }
        {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            engine
                .set_mesh_shared(Arc::clone(&mesh_arc))
                .map_err(|e| e.to_string())?;
            let mut cur = inner
                .current_asset_id
                .lock()
                .map_err(|_| "asset state lock poisoned".to_string())?;
            *cur = mesh_arc.asset_id.clone();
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
        let loaded = load_asset_from_manifest(&inner.manifest, &asset_id, &inner.user_assets_dir)
            .map_err(|e| e.to_string())?;
        let mesh_arc = Arc::new(loaded.mesh);
        if let Ok(mut cached) = inner.cached_mesh.lock() {
            *cached = Arc::clone(&mesh_arc);
        }
        {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            engine.set_mesh_shared(mesh_arc).map_err(|e| e.to_string())?;
            let mut cur = inner
                .current_asset_id
                .lock()
                .map_err(|_| "asset state lock poisoned".to_string())?;
            *cur = asset_id;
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
        let loaded = load_asset_from_manifest(&inner.manifest, &asset_id, &inner.user_assets_dir)
            .map_err(|e| e.to_string())?;
        let payload = pack_mesh_binary_frame(&loaded.mesh)?;
        let mesh_arc = Arc::new(loaded.mesh);
        if let Ok(mut cached) = inner.cached_mesh.lock() {
            *cached = Arc::clone(&mesh_arc);
        }
        {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            engine.set_mesh_shared(mesh_arc).map_err(|e| e.to_string())?;
            let mut cur = inner
                .current_asset_id
                .lock()
                .map_err(|_| "asset state lock poisoned".to_string())?;
            *cur = asset_id;
        }
        Ok(Response::new(payload))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn import_mesh_bytes(
    state: tauri::State<'_, AppState>,
    filename: String,
    bytes: Vec<u8>,
    optimize_enabled: Option<bool>,
    max_tris: Option<usize>,
) -> Result<Response, String> {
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
            enabled: optimize_enabled.unwrap_or(true),
            max_tris: max_tris.unwrap_or(45_000).clamp(1_000, 500_000),
            ..Default::default()
        };
        let loaded = import_mesh_from_file_with_budget(&dest, Some(&safe_id), None, budget)
            .map_err(|e| e.to_string())?;
        if let Ok(mut rep) = inner.last_mesh_report.lock() {
            *rep = loaded.optimization;
        }
        let payload = pack_mesh_binary_frame(&loaded.mesh)?;
        let mesh_arc = Arc::new(loaded.mesh);
        if let Ok(mut cached) = inner.cached_mesh.lock() {
            *cached = Arc::clone(&mesh_arc);
        }
        {
            let mut engine_guard = lock_engine_recover(&inner.engine);
            let engine = ensure_engine(&mut engine_guard, &inner)?;
            engine
                .set_mesh_shared(Arc::clone(&mesh_arc))
                .map_err(|e| e.to_string())?;
            let mut cur = inner
                .current_asset_id
                .lock()
                .map_err(|_| "asset state lock poisoned".to_string())?;
            *cur = mesh_arc.asset_id.clone();
        }
        Ok(Response::new(payload))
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
    filename: String,
    bytes: Vec<u8>,
) -> Result<String, String> {
    let inner = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        if bytes.is_empty() || bytes.len() > MAX_IPC_UPLOAD_BYTES {
            return Err("uploaded HDRI must be 1 byte..=64 MiB".to_string());
        }
        let clean_name = filename.trim();
        let ext = Path::new(clean_name)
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
        Ok(clean_name.to_string())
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Heliodon Studio");
}
