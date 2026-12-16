//! Android JNI bridge (`crates/formcore-jni`) binding `SurfaceView` `ANativeWindow`
//! to `wgpu 31` + `FormCoreEngine` with synchronous `onSurfaceDestroyed` drop and opaque handle table.

use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, Once, OnceLock};

#[cfg(target_os = "android")]
use formcore::capability::{probe_adapter_tier, select_surface_format};
use formcore::capability::{SurfaceSelection, SurfaceTargetProfile};
use formcore::procedural::generate_procedural;
use formcore::storage::{PresetCategory, PresetFile, PresetSourceApp};
use formcore::uniforms::GizmoUniforms;
use formcore::{
    encode_rgba8_png, pick_pixel_from_rgba8, FormCoreEngine, FormMesh, GizmoController,
    HeadlessConfig, HeliodonState, StateController,
};
use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jbyteArray, jfloat, jint, jlong, jstring, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;
use wgpu::{
    Backends, CurrentSurfaceTexture, Device, Instance, InstanceDescriptor, InstanceFlags, Queue,
    Surface, SurfaceConfiguration, TextureFormat, TextureViewDescriptor,
};
#[cfg(target_os = "android")]
use wgpu::{
    Adapter, Backend, CompositeAlphaMode, DeviceDescriptor, Limits, PowerPreference, PresentMode,
    RequestAdapterOptions, TextureUsages,
};

#[cfg(target_os = "android")]
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
};

#[cfg(target_os = "android")]
#[link(name = "log")]
extern "C" {
    fn __android_log_write(
        prio: std::ffi::c_int,
        tag: *const std::ffi::c_char,
        text: *const std::ffi::c_char,
    ) -> std::ffi::c_int;
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
enum LogLevel {
    Debug = 3,
    Info = 4,
    Warn = 5,
    Error = 6,
}

fn log_android(level: LogLevel, msg: &str) {
    #[cfg(target_os = "android")]
    {
        use std::ffi::CString;
        const TAG: &[u8] = b"formcore_jni\0";
        let clean = msg.replace('\0', " ");
        if let Ok(c_msg) = CString::new(clean) {
            // SAFETY: Static NUL-terminated tag and valid CString message pointer.
            unsafe {
                __android_log_write(
                    level as std::ffi::c_int,
                    TAG.as_ptr().cast(),
                    c_msg.as_ptr(),
                );
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (level, msg);
    }
}

static PANIC_HOOK_ONCE: Once = Once::new();

fn ensure_panic_hook() {
    #[cfg(target_os = "android")]
    PANIC_HOOK_ONCE.call_once(|| {
        let prev = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "non-string panic payload".to_string()
            };
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "<unknown>".to_string());
            log_android(LogLevel::Error, &format!("RUST PANIC at {loc}: {payload}"));
            prev(info);
        }));
    });
    #[cfg(not(target_os = "android"))]
    PANIC_HOOK_ONCE.call_once(|| {});
}

fn resolve_mesh_for_asset(asset_id: &str) -> Option<FormMesh> {
    match formcore_io::load_builtin_mesh(asset_id) {
        Ok(Some(m)) => return Some(m),
        Ok(None) => {}
        Err(e) => {
            log_android(
                LogLevel::Error,
                &format!("load_builtin_mesh('{asset_id}') failed: {e}"),
            );
        }
    }
    generate_procedural(asset_id)
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize3(v: [f32; 3]) -> Option<[f32; 3]> {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq <= 1e-8 {
        return None;
    }
    let inv = len_sq.sqrt().recip();
    Some([v[0] * inv, v[1] * inv, v[2] * inv])
}

#[cfg(target_os = "android")]
struct NativeWindowGuard(*mut ndk_sys::ANativeWindow);

#[cfg(target_os = "android")]
// SAFETY: `ANativeWindow` in Android NDK is thread-safe and ref-counted (`acquire`/`release`).
unsafe impl Send for NativeWindowGuard {}
#[cfg(target_os = "android")]
// SAFETY: Same ref-counted NDK handle guarantee; guarded by engine `Mutex`.
unsafe impl Sync for NativeWindowGuard {}

#[cfg(target_os = "android")]
impl Drop for NativeWindowGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Paired with `ANativeWindow_fromSurface`; dropped AFTER `wgpu::Surface`
            // because `ActiveSurface::surface` is declared first in struct field order.
            unsafe { ndk_sys::ANativeWindow_release(self.0) };
            self.0 = std::ptr::null_mut();
        }
    }
}

struct ActiveSurface {
    // Field order matters: `surface` MUST drop before `_window_guard`.
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    selection: SurfaceSelection,
    #[cfg(target_os = "android")]
    _window_guard: NativeWindowGuard,
}

#[derive(Default)]
struct ResidentGpu {
    #[cfg(target_os = "android")]
    surface_instance: Option<Instance>,
    #[cfg(target_os = "android")]
    surface_adapter: Option<Adapter>,
    device_and_queue: Option<(Device, Queue, TierState)>,
    headless_engine: Option<(FormCoreEngine, String)>,
    first_frame_logged: bool,
}

struct TierState {
    #[allow(dead_code)]
    tier: formcore::TierConfig,
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    resolve_format: TextureFormat,
    engine: FormCoreEngine,
    offscreen_engine: FormCoreEngine,
    loaded_surface_asset_id: String,
    loaded_offscreen_asset_id: String,
}

pub struct AndroidEngineHandle {
    #[allow(dead_code)]
    instance: Instance,
    // Lock ordering invariant (strict ascending):
    // resident -> active_surface -> state -> gizmo -> cached_mesh -> dirty -> backend_info
    resident: Mutex<ResidentGpu>,
    active_surface: Mutex<Option<ActiveSurface>>,
    state: Mutex<StateController>,
    gizmo: Mutex<GizmoController>,
    cached_mesh: Mutex<FormMesh>,
    dirty: Mutex<bool>,
    backend_info: Mutex<String>,
}

static NEXT_HANDLE_ID: AtomicI64 = AtomicI64::new(1);
static HANDLE_TABLE: OnceLock<Mutex<HashMap<jlong, Arc<AndroidEngineHandle>>>> = OnceLock::new();

fn handle_table() -> &'static Mutex<HashMap<jlong, Arc<AndroidEngineHandle>>> {
    HANDLE_TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn register_handle(engine: AndroidEngineHandle) -> Option<jlong> {
    let id = NEXT_HANDLE_ID.fetch_add(1, Ordering::Relaxed);
    if id <= 0 {
        return None;
    }
    let mut map = handle_table().lock().ok()?;
    map.insert(id, Arc::new(engine));
    Some(id)
}

fn lookup_handle(handle: jlong) -> Option<Arc<AndroidEngineHandle>> {
    if handle <= 0 {
        return None;
    }
    let map = handle_table().lock().ok()?;
    map.get(&handle).cloned()
}

fn remove_handle(handle: jlong) -> Option<Arc<AndroidEngineHandle>> {
    if handle <= 0 {
        return None;
    }
    let mut map = handle_table().lock().ok()?;
    map.remove(&handle)
}

impl AndroidEngineHandle {
    pub fn new_host_or_gpu(_init_headless_engine: bool) -> Result<Self, String> {
        ensure_panic_hook();
        let instance = Instance::new(InstanceDescriptor {
            backends: Backends::VULKAN | Backends::GL,
            flags: InstanceFlags::default(),
            ..InstanceDescriptor::new_without_display_handle()
        });
        let default_mesh = generate_procedural("proc_sphere")
            .unwrap_or_else(|| FormMesh::new("proc_sphere", Vec::new(), Vec::new()));
        Ok(Self {
            instance,
            resident: Mutex::new(ResidentGpu::default()),
            active_surface: Mutex::new(None),
            state: Mutex::new(StateController::default()),
            gizmo: Mutex::new(GizmoController::default()),
            cached_mesh: Mutex::new(default_mesh),
            dirty: Mutex::new(true),
            backend_info: Mutex::new("Init".to_string()),
        })
    }

    fn set_backend_info(&self, info: impl Into<String>) {
        let mut bi = self.backend_info.lock().unwrap_or_else(|e| e.into_inner());
        *bi = info.into();
    }

    pub fn backend_info(&self) -> String {
        self.backend_info
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn sync_cached_mesh_to(&self, asset_id: &str) {
        if let Ok(mut cm) = self.cached_mesh.lock() {
            if cm.asset_id != asset_id {
                if let Some(m) = resolve_mesh_for_asset(asset_id) {
                    log_android(
                        LogLevel::Info,
                        &format!(
                            "loaded mesh '{}' (verts={}, indices={})",
                            m.asset_id,
                            m.vertices.len(),
                            m.indices.len()
                        ),
                    );
                    *cm = m;
                } else {
                    log_android(
                        LogLevel::Warn,
                        &format!("asset '{asset_id}' not found; keeping '{}'", cm.asset_id),
                    );
                }
            }
        }
    }

    fn mark_dirty(&self) {
        let mut d = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
        *d = true;
    }

    pub fn set_state_json(&self, json: &str) -> Result<(), String> {
        let parsed = HeliodonState::from_json_str(json).map_err(|e| {
            let msg = e.to_string();
            log_android(LogLevel::Error, &format!("set_state_json invalid: {msg}"));
            msg
        })?;
        let next_asset_id = parsed.asset.asset_id.clone();
        {
            let mut st = self.state.lock().map_err(|_| "state lock poisoned")?;
            *st.state_mut() = parsed;
            if let Ok(mut g) = self.gizmo.lock() {
                g.sync_immediate(st.state());
            }
        }
        self.sync_cached_mesh_to(&next_asset_id);
        self.mark_dirty();
        Ok(())
    }

    pub fn export_state_json(&self) -> Result<String, String> {
        let st = self.state.lock().map_err(|_| "state lock poisoned")?;
        st.export_json().map_err(|e| e.to_string())
    }

    pub fn orbit_camera(&self, delta_yaw_deg: f32, delta_pitch_deg: f32) -> Result<(), String> {
        if !delta_yaw_deg.is_finite() || !delta_pitch_deg.is_finite() {
            return Err("non-finite orbit delta".to_string());
        }
        let mut st = self.state.lock().map_err(|_| "state lock poisoned")?;
        if st.state().camera.locked {
            return Ok(());
        }
        {
            let next = st.state_mut();
            next.camera.yaw_deg = (next.camera.yaw_deg + delta_yaw_deg).rem_euclid(360.0);
            next.camera.pitch_deg = (next.camera.pitch_deg + delta_pitch_deg).clamp(-85.0, 85.0);
        }
        drop(st);
        self.mark_dirty();
        Ok(())
    }

    pub fn zoom_camera(&self, delta_distance: f32) -> Result<(), String> {
        if !delta_distance.is_finite() {
            return Err("non-finite zoom delta".to_string());
        }
        let mut st = self.state.lock().map_err(|_| "state lock poisoned")?;
        if st.state().camera.locked {
            return Ok(());
        }
        {
            let next = st.state_mut();
            next.camera.distance = (next.camera.distance + delta_distance).clamp(1.5, 14.0);
        }
        drop(st);
        self.mark_dirty();
        Ok(())
    }

    pub fn pan_camera(&self, dx: f32, dy: f32) -> Result<(), String> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err("non-finite pan delta".to_string());
        }
        let mut st = self.state.lock().map_err(|_| "state lock poisoned")?;
        if st.state().camera.locked {
            return Ok(());
        }
        {
            let next = st.state_mut();
            let az = next.camera.yaw_deg.to_radians();
            let el = next.camera.pitch_deg.to_radians();
            let dir = [el.cos() * az.sin(), el.sin(), el.cos() * az.cos()];
            let forward = [-dir[0], -dir[1], -dir[2]];
            let world_up = [0.0_f32, 1.0_f32, 0.0_f32];
            let right = normalize3(cross3(forward, world_up))
                .unwrap_or_else(|| [az.cos(), 0.0, -az.sin()]);
            let cam_up = normalize3(cross3(right, forward)).unwrap_or(world_up);
            for i in 0..3 {
                let shifted = next.camera.target[i] + right[i] * dx + cam_up[i] * dy;
                next.camera.target[i] = shifted.clamp(-2.5, 2.5);
            }
        }
        drop(st);
        self.mark_dirty();
        Ok(())
    }

    pub fn orbit_key_light(&self, delta_az_deg: f32, delta_el_deg: f32) -> Result<(), String> {
        if !delta_az_deg.is_finite() || !delta_el_deg.is_finite() {
            return Err("non-finite key light delta".to_string());
        }
        let mut st = self.state.lock().map_err(|_| "state lock poisoned")?;
        {
            let next = st.state_mut();
            if let Some(key) = next.lighting.lights.first_mut() {
                key.azimuth_deg =
                    ((key.azimuth_deg + delta_az_deg + 180.0).rem_euclid(360.0)) - 180.0;
                key.elevation_deg = (key.elevation_deg + delta_el_deg).clamp(-90.0, 90.0);
            }
            next.lighting.active_preset_id = None;
        }
        drop(st);
        self.mark_dirty();
        Ok(())
    }

    pub fn gizmo_pointer_down(
        &self,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        place_highlight: bool,
    ) -> i32 {
        if !x_logical.is_finite()
            || !y_logical.is_finite()
            || !view_w.is_finite()
            || !view_h.is_finite()
            || view_w <= 0.0
            || view_h <= 0.0
        {
            return -1;
        }
        let Ok(mut st) = self.state.lock() else {
            return -1;
        };
        let Ok(mut g) = self.gizmo.lock() else {
            return -1;
        };
        let Ok(cm) = self.cached_mesh.lock() else {
            return -1;
        };
        let hit = g.pointer_down(
            &mut st,
            &cm,
            x_logical,
            y_logical,
            view_w,
            view_h,
            0,
            false,
            place_highlight,
            place_highlight,
        );
        drop(cm);
        drop(g);
        drop(st);
        if hit.is_some() {
            self.mark_dirty();
        }
        hit.map(|i| i as i32).unwrap_or(-1)
    }

    pub fn gizmo_pointer_move(
        &self,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        place_highlight: bool,
    ) -> bool {
        if !x_logical.is_finite()
            || !y_logical.is_finite()
            || !view_w.is_finite()
            || !view_h.is_finite()
            || view_w <= 0.0
            || view_h <= 0.0
        {
            return false;
        }
        let Ok(mut st) = self.state.lock() else {
            return false;
        };
        let Ok(mut g) = self.gizmo.lock() else {
            return false;
        };
        let Ok(cm) = self.cached_mesh.lock() else {
            return false;
        };
        let changed = g.pointer_move(
            &mut st,
            &cm,
            x_logical,
            y_logical,
            view_w,
            view_h,
            false,
            place_highlight,
            place_highlight,
        );
        drop(cm);
        drop(g);
        drop(st);
        if changed {
            self.mark_dirty();
        }
        changed
    }

    pub fn gizmo_pointer_up(&self) -> bool {
        let Ok(mut st) = self.state.lock() else {
            return false;
        };
        let Ok(mut g) = self.gizmo.lock() else {
            return false;
        };
        let was_drag = g.pointer_up(&mut st);
        let anim = g.is_animating();
        drop(g);
        drop(st);
        if was_drag || anim {
            self.mark_dirty();
        }
        was_drag
    }

    pub fn gizmo_place_highlight(
        &self,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
    ) -> bool {
        if !x_logical.is_finite()
            || !y_logical.is_finite()
            || !view_w.is_finite()
            || !view_h.is_finite()
            || view_w <= 0.0
            || view_h <= 0.0
        {
            return false;
        }
        let Ok(mut st) = self.state.lock() else {
            return false;
        };
        let Ok(mut g) = self.gizmo.lock() else {
            return false;
        };
        let Ok(cm) = self.cached_mesh.lock() else {
            return false;
        };
        let idx = g
            .selected_idx
            .min(st.state().lighting.lights.len().saturating_sub(1));
        st.begin_gesture();
        let hit = g.place_highlight_on_mesh(&mut st, &cm, x_logical, y_logical, view_w, view_h, idx);
        st.commit_gesture();
        drop(cm);
        drop(g);
        drop(st);
        if hit {
            self.mark_dirty();
        }
        hit
    }

    pub fn gizmo_tick_fade(&self, dt_ms: f32) -> bool {
        if !dt_ms.is_finite() || dt_ms < 0.0 {
            return false;
        }
        let Ok(st) = self.state.lock() else {
            return false;
        };
        let Ok(mut g) = self.gizmo.lock() else {
            return false;
        };
        let was = g.is_animating();
        let still = g.tick_fade(st.state(), dt_ms);
        drop(g);
        drop(st);
        if was || still {
            self.mark_dirty();
        }
        still
    }

    pub fn undo(&self) -> bool {
        let Ok(mut st) = self.state.lock() else {
            return false;
        };
        let changed = st.undo();
        let next_asset_id = if changed {
            if let Ok(mut g) = self.gizmo.lock() {
                g.sync_immediate(st.state());
            }
            Some(st.state().asset.asset_id.clone())
        } else {
            None
        };
        drop(st);
        if let Some(asset_id) = next_asset_id {
            self.sync_cached_mesh_to(&asset_id);
            self.mark_dirty();
        }
        changed
    }

    pub fn redo(&self) -> bool {
        let Ok(mut st) = self.state.lock() else {
            return false;
        };
        let changed = st.redo();
        let next_asset_id = if changed {
            if let Ok(mut g) = self.gizmo.lock() {
                g.sync_immediate(st.state());
            }
            Some(st.state().asset.asset_id.clone())
        } else {
            None
        };
        drop(st);
        if let Some(asset_id) = next_asset_id {
            self.sync_cached_mesh_to(&asset_id);
            self.mark_dirty();
        }
        changed
    }

    pub fn camera_slot_save(&self, slot_idx: usize) -> bool {
        let Ok(mut st) = self.state.lock() else {
            return false;
        };
        st.save_camera_slot(slot_idx)
    }

    pub fn camera_slot_recall(&self, slot_idx: usize) -> bool {
        let Ok(mut st) = self.state.lock() else {
            return false;
        };
        let ok = st.recall_camera_slot(slot_idx);
        drop(st);
        if ok {
            self.mark_dirty();
        }
        ok
    }

    fn create_headless_engine_with_fallback() -> Result<FormCoreEngine, String> {
        let attempts = [
            HeadlessConfig {
                profile: SurfaceTargetProfile::Android,
                force_tier2: false,
                force_fallback_adapter: false,
                ..Default::default()
            },
            HeadlessConfig {
                profile: SurfaceTargetProfile::Android,
                force_tier2: false,
                force_fallback_adapter: true,
                ..Default::default()
            },
            HeadlessConfig {
                profile: SurfaceTargetProfile::Android,
                force_tier2: true,
                force_fallback_adapter: true,
                msaa_enabled: Some(false),
                ..Default::default()
            },
            HeadlessConfig {
                profile: SurfaceTargetProfile::Android,
                force_tier2: true,
                force_fallback_adapter: true,
                msaa_enabled: Some(false),
                shadow_map_size_override: Some(256),
            },
        ];
        let mut last_err = String::new();
        for (idx, cfg) in attempts.into_iter().enumerate() {
            match panic::catch_unwind(AssertUnwindSafe(|| FormCoreEngine::new_headless(cfg))) {
                Ok(Ok(engine)) => {
                    log_android(
                        LogLevel::Info,
                        &format!(
                            "headless FormCoreEngine initialized (attempt={idx}, tier={}, fallback={}, msaa={:?})",
                            engine.tier().tier as u32,
                            cfg.force_fallback_adapter,
                            cfg.msaa_enabled
                        ),
                    );
                    return Ok(engine);
                }
                Ok(Err(e)) => {
                    last_err = e.to_string();
                    log_android(
                        LogLevel::Warn,
                        &format!("headless FormCoreEngine attempt {idx} failed: {last_err}"),
                    );
                }
                Err(_) => {
                    last_err = format!("attempt {idx} panicked inside wgpu/FormCoreEngine");
                    log_android(
                        LogLevel::Error,
                        &format!("headless FormCoreEngine attempt {idx} panicked"),
                    );
                }
            }
        }
        Err(format!("headless engine init failed: {last_err}"))
    }

    fn ensure_headless_if_needed(&self) -> Result<(), String> {
        {
            let res = self
                .resident
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if res.device_and_queue.is_some() || res.headless_engine.is_some() {
                return Ok(());
            }
        }
        // Build headless engine WITHOUT holding `self.resident` so any panic never poisons it.
        let engine = Self::create_headless_engine_with_fallback()?;
        let mut res = self
            .resident
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if res.headless_engine.is_none() {
            res.headless_engine = Some((engine, "proc_sphere".to_string()));
        }
        Ok(())
    }

    fn sync_engine_mesh(engine: &mut FormCoreEngine, loaded_id: &mut String, mesh: &FormMesh) {
        if mesh.asset_id != *loaded_id {
            match engine.set_mesh(mesh) {
                Ok(()) => {
                    *loaded_id = mesh.asset_id.clone();
                }
                Err(e) => {
                    log_android(
                        LogLevel::Error,
                        &format!("engine.set_mesh('{}') failed: {e}", mesh.asset_id),
                    );
                }
            }
        }
    }

    fn build_gizmo_pair(&self, state: &HeliodonState) -> Option<(GizmoUniforms, GizmoUniforms)> {
        if !state.ui.gizmos_visible {
            return None;
        }
        let g = self.gizmo.lock().ok()?;
        Some((
            g.build_gizmo_uniforms(state, 0),
            g.build_gizmo_uniforms(state, 1),
        ))
    }

    pub fn render_to_rgba8(&self, width: u32, height: u32, dpr: f32) -> Result<Vec<u8>, String> {
        if width == 0 || height == 0 {
            return Err("render_to_rgba8 dimensions must be > 0".to_string());
        }
        let clean_dpr = if dpr.is_finite() {
            dpr.clamp(1.0, 4.0)
        } else {
            1.0
        };
        let state_snapshot = {
            let st = self.state.lock().map_err(|_| "state lock poisoned")?;
            st.state().clone()
        };
        let gizmo_pair = self.build_gizmo_pair(&state_snapshot);

        self.ensure_headless_if_needed()?;
        let mut res = self
            .resident
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, tier_state)) = res.device_and_queue.as_mut() {
            if let Ok(cm) = self.cached_mesh.lock() {
                Self::sync_engine_mesh(
                    &mut tier_state.offscreen_engine,
                    &mut tier_state.loaded_offscreen_asset_id,
                    &cm,
                );
            }
            let rendered = tier_state
                .offscreen_engine
                .render_full_to_rgba8(
                    &state_snapshot,
                    None,
                    gizmo_pair.as_ref().map(|(f, b)| (f, b)),
                    width,
                    height,
                    clean_dpr,
                    false,
                )
                .map_err(|e| {
                    let msg = e.to_string();
                    log_android(LogLevel::Error, &format!("offscreen_engine render_to_rgba8 failed: {msg}"));
                    msg
                })?;
            return Ok(rendered.rgba8);
        }

        let (headless, loaded_id) = res
            .headless_engine
            .as_mut()
            .ok_or_else(|| "headless engine missing".to_string())?;
        if let Ok(cm) = self.cached_mesh.lock() {
            Self::sync_engine_mesh(headless, loaded_id, &cm);
        }
        let rendered = headless
            .render_full_to_rgba8(
                &state_snapshot,
                None,
                gizmo_pair.as_ref().map(|(f, b)| (f, b)),
                width,
                height,
                clean_dpr,
                false,
            )
            .map_err(|e| {
                let msg = e.to_string();
                log_android(LogLevel::Error, &format!("headless render_to_rgba8 failed: {msg}"));
                msg
            })?;
        drop(res);
        let cur_info = self.backend_info();
        if !matches!(cur_info.as_str(), "Vulkan" | "GLES") {
            self.set_backend_info("Offscreen");
        }
        Ok(rendered.rgba8)
    }

    pub fn render_png_bytes(
        &self,
        width_px: u32,
        height_px: u32,
        transparent_bg: bool,
    ) -> Result<Vec<u8>, String> {
        let w = width_px.clamp(64, 2048);
        let h = height_px.clamp(64, 2048);
        let state_snapshot = {
            let st = self.state.lock().map_err(|_| "state lock poisoned")?;
            st.state().clone()
        };
        self.ensure_headless_if_needed()?;
        let mut res = self
            .resident
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, tier_state)) = res.device_and_queue.as_mut() {
            if let Ok(cm) = self.cached_mesh.lock() {
                Self::sync_engine_mesh(
                    &mut tier_state.offscreen_engine,
                    &mut tier_state.loaded_offscreen_asset_id,
                    &cm,
                );
            }
            let rendered = tier_state
                .offscreen_engine
                .render_full_to_rgba8(&state_snapshot, None, None, w, h, 1.0, transparent_bg)
                .map_err(|e| e.to_string())?;
            return encode_rgba8_png(rendered.width, rendered.height, &rendered.rgba8)
                .map_err(|e| e.to_string());
        }
        let (headless, loaded_id) = res
            .headless_engine
            .as_mut()
            .ok_or_else(|| "headless engine missing".to_string())?;
        if let Ok(cm) = self.cached_mesh.lock() {
            Self::sync_engine_mesh(headless, loaded_id, &cm);
        }
        let rendered = headless
            .render_full_to_rgba8(&state_snapshot, None, None, w, h, 1.0, transparent_bg)
            .map_err(|e| e.to_string())?;
        encode_rgba8_png(rendered.width, rendered.height, &rendered.rgba8).map_err(|e| e.to_string())
    }

    pub fn pick_pixel_json(&self, x_px: u32, y_px: u32, view_w: u32, view_h: u32) -> String {
        let vw = view_w.max(1);
        let vh = view_h.max(1);
        let max_side = vw.max(vh);
        let scale = if max_side > 1024 {
            1024.0 / (max_side as f32)
        } else {
            1.0
        };
        let w = ((vw as f32 * scale).round() as u32).clamp(64, 1024);
        let h = ((vh as f32 * scale).round() as u32).clamp(64, 1024);
        let state_snapshot = match self.state.lock() {
            Ok(st) => st.state().clone(),
            Err(_) => return "{\"valid\":false}".to_string(),
        };
        if self.ensure_headless_if_needed().is_err() {
            return "{\"valid\":false}".to_string();
        }
        let frame_res = {
            let mut res = self
                .resident
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some((_, _, tier_state)) = res.device_and_queue.as_mut() {
                if let Ok(cm) = self.cached_mesh.lock() {
                    Self::sync_engine_mesh(
                        &mut tier_state.offscreen_engine,
                        &mut tier_state.loaded_offscreen_asset_id,
                        &cm,
                    );
                }
                tier_state
                    .offscreen_engine
                    .render_full_to_rgba8(&state_snapshot, None, None, w, h, 1.0, false)
            } else {
                let Some((headless, loaded_id)) = res.headless_engine.as_mut() else {
                    return "{\"valid\":false}".to_string();
                };
                if let Ok(cm) = self.cached_mesh.lock() {
                    Self::sync_engine_mesh(headless, loaded_id, &cm);
                }
                headless.render_full_to_rgba8(&state_snapshot, None, None, w, h, 1.0, false)
            }
        };
        let Ok(frame) = frame_res else {
            return "{\"valid\":false}".to_string();
        };
        let sx = ((x_px as f32 * (frame.width as f32 / vw as f32)).round() as u32)
            .min(frame.width.saturating_sub(1));
        let sy = ((y_px as f32 * (frame.height as f32 / vh as f32)).round() as u32)
            .min(frame.height.saturating_sub(1));
        let Some(px) = pick_pixel_from_rgba8(&frame.rgba8, frame.width, frame.height, sx, sy)
        else {
            return "{\"valid\":false}".to_string();
        };
        let hex = String::from_utf8_lossy(&px.hex);
        format!(
            "{{\"valid\":true,\"r\":{},\"g\":{},\"b\":{},\"a\":{},\"oklabLPct\":{:.1},\"hDeg\":{:.1},\"sPct\":{:.1},\"lPct\":{:.1},\"hex\":\"{}\"}}",
            px.r, px.g, px.b, px.a, px.oklab_l_pct, px.h_deg, px.s_pct, px.l_pct, hex
        )
    }

    pub fn export_preset_json(&self, name: &str) -> Result<String, String> {
        let st = self.state.lock().map_err(|_| "state lock poisoned")?;
        let preset = PresetFile::from_state(
            name,
            PresetCategory::Custom,
            PresetSourceApp::Android,
            st.state(),
        )
        .map_err(|e| e.to_string())?;
        serde_json::to_string_pretty(&preset).map_err(|e| e.to_string())
    }

    pub fn import_preset_json(&self, json: &str) -> Result<String, String> {
        let preset: PresetFile = serde_json::from_str(json).map_err(|e| e.to_string())?;
        preset.validate().map_err(|e| e.to_string())?;
        let (next_asset_id, next_json) = {
            let mut st = self.state.lock().map_err(|_| "state lock poisoned")?;
            let mut next = st.state().clone();
            next.asset.asset_id = preset.asset_id.clone();
            next.lighting = preset.lighting.clone();
            next.material = preset.material.clone();
            if let Some(cam) = preset.camera.clone() {
                next.camera = cam;
            }
            if let Some(vs) = preset.value_study.clone() {
                next.value_study = vs;
            }
            let asset_id = next.asset.asset_id.clone();
            *st.state_mut() = next.clone();
            if let Ok(mut g) = self.gizmo.lock() {
                g.sync_immediate(st.state());
            }
            let serialized = next.to_json_string().map_err(|e| e.to_string())?;
            (asset_id, serialized)
        };
        self.sync_cached_mesh_to(&next_asset_id);
        self.mark_dirty();
        Ok(next_json)
    }

    /// Synchronously drops `wgpu::Surface` while preserving resident `Device` & pipelines.
    /// Always recovers from poisoned mutexes so `ANativeWindow` never outlives `onSurfaceDestroyed`.
    pub fn detach_surface_sync(&self) {
        let mut surf = self
            .active_surface
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if surf.is_some() {
            log_android(LogLevel::Info, "detach_surface_sync dropping active wgpu::Surface");
        }
        drop(surf.take());
    }

    #[cfg(target_os = "android")]
    fn request_android_device(
        adapter: &Adapter,
        label: &str,
    ) -> Result<(Device, Queue), String> {
        let adapter_limits = adapter.limits();
        let candidates = [
            (
                "downlevel_defaults",
                Limits::downlevel_defaults()
                    .using_resolution(adapter_limits.clone())
                    .using_alignment(adapter_limits.clone()),
            ),
            (
                "downlevel_webgl2_defaults",
                Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter_limits.clone())
                    .using_alignment(adapter_limits.clone()),
            ),
            ("adapter_limits", adapter_limits),
        ];
        let mut last_err = String::new();
        for (limit_name, limits) in candidates {
            match pollster::block_on(adapter.request_device(&DeviceDescriptor {
                label: Some("formcore-android-device"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                default_queue: Default::default(),
                experimental_features: Default::default(),
                memory_hints: Default::default(),
                trace: Default::default(),
            })) {
                Ok(pair) => {
                    log_android(
                        LogLevel::Info,
                        &format!("request_device succeeded on {label} using {limit_name}"),
                    );
                    return Ok(pair);
                }
                Err(e) => {
                    last_err = format!("{limit_name}: {e}");
                    log_android(
                        LogLevel::Warn,
                        &format!("request_device failed on {label} ({last_err})"),
                    );
                }
            }
        }
        Err(format!("request_device failed: {last_err}"))
    }

    #[cfg(target_os = "android")]
    fn build_surface_config(
        device: &Device,
        caps: &wgpu::SurfaceCapabilities,
        selection: SurfaceSelection,
        width: u32,
        height: u32,
    ) -> SurfaceConfiguration {
        let max_dim = device.limits().max_texture_dimension_2d.max(64);
        let w = width.clamp(64, max_dim);
        let h = height.clamp(64, max_dim);
        let alpha_mode = if caps.alpha_modes.contains(&CompositeAlphaMode::Opaque) {
            CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes
                .first()
                .copied()
                .unwrap_or(CompositeAlphaMode::Opaque)
        };
        let present_mode = if caps.present_modes.contains(&PresentMode::Fifo) {
            PresentMode::Fifo
        } else {
            caps.present_modes
                .first()
                .copied()
                .unwrap_or(PresentMode::Fifo)
        };
        SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format: selection.format,
            width: w,
            height: h,
            present_mode,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
            color_space: wgpu::SurfaceColorSpace::Auto,
        }
    }

    #[cfg(target_os = "android")]
    fn build_engines_for_surface(
        device: &Device,
        queue: &Queue,
        adapter: &Adapter,
        resolve_format: TextureFormat,
        attempt_label: &str,
    ) -> Result<(formcore::TierConfig, FormCoreEngine, FormCoreEngine), String> {
        let mut last_err = String::new();
        for force_tier2 in [false, true] {
            let tier = probe_adapter_tier(adapter, SurfaceTargetProfile::Android, force_tier2);
            log_android(
                LogLevel::Info,
                &format!(
                    "attempt {attempt_label}: building FormCoreEngine (force_tier2={force_tier2}, tier={tier:?}, resolve={resolve_format:?})"
                ),
            );
            let res = panic::catch_unwind(AssertUnwindSafe(|| -> Result<(FormCoreEngine, FormCoreEngine), String> {
                let engine = FormCoreEngine::from_surface_device(
                    device.clone(),
                    queue.clone(),
                    tier,
                    resolve_format,
                )
                .map_err(|e| format!("FormCoreEngine init failed: {e}"))?;
                let offscreen_engine = FormCoreEngine::from_surface_device(
                    device.clone(),
                    queue.clone(),
                    tier,
                    TextureFormat::Rgba8Unorm,
                )
                .map_err(|e| format!("FormCoreEngine offscreen init failed: {e}"))?;
                Ok((engine, offscreen_engine))
            }));
            match res {
                Ok(Ok((engine, offscreen_engine))) => {
                    return Ok((tier, engine, offscreen_engine));
                }
                Ok(Err(e)) => {
                    last_err = format!("{attempt_label} (tier2={force_tier2}): {e}");
                    log_android(LogLevel::Warn, &last_err);
                }
                Err(_) => {
                    last_err = format!(
                        "{attempt_label} (tier2={force_tier2}): panicked inside FormCoreEngine::from_surface_device"
                    );
                    log_android(LogLevel::Error, &last_err);
                }
            }
        }
        Err(last_err)
    }

    #[cfg(target_os = "android")]
    pub fn attach_android_surface(
        &self,
        window_ptr: *mut ndk_sys::ANativeWindow,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        let non_null = std::ptr::NonNull::new(window_ptr)
            .ok_or_else(|| "null ANativeWindow pointer".to_string())?;

        log_android(
            LogLevel::Info,
            &format!("attach_android_surface(window={window_ptr:?}, width={width}, height={height})"),
        );

        // Ensure any previous surface on this or an older ANativeWindow is dropped first
        // so Vulkan/EGL never hit VK_ERROR_NATIVE_WINDOW_IN_USE_KHR or EGL_BAD_ALLOC.
        self.detach_surface_sync();

        // SAFETY: Validated non-null `ANativeWindow` obtained via `ANativeWindow_fromSurface`.
        // Ownership transfers immediately to `NativeWindowGuard` so error returns also release cleanly.
        let guard = NativeWindowGuard(window_ptr);
        let raw_window = AndroidNdkWindowHandle::new(non_null.cast());
        let make_raw_target = || wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(RawDisplayHandle::Android(AndroidDisplayHandle::new())),
            raw_window_handle: RawWindowHandle::AndroidNdk(raw_window),
        };

        // Snapshot resident handles WITHOUT holding `self.resident` across wgpu initialization
        // or surface.configure, so a panic in any backend attempt can never poison `self.resident`.
        let existing = {
            let res_guard = self
                .resident
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let (Some(instance), Some(adapter), Some((device, _, tier_state))) = (
                res_guard.surface_instance.as_ref(),
                res_guard.surface_adapter.as_ref(),
                res_guard.device_and_queue.as_ref(),
            ) {
                Some((
                    instance.clone(),
                    adapter.clone(),
                    device.clone(),
                    tier_state.resolve_format,
                ))
            } else {
                None
            }
        };

        let (surface, config, selection, backend_label) =
            if let Some((instance, adapter, device, resident_format)) = existing {
                log_android(
                    LogLevel::Info,
                    "re-attaching Android Surface to resident instance/device",
                );
                let reattach_res = panic::catch_unwind(AssertUnwindSafe(|| -> Result<_, String> {
                    // SAFETY: `raw_window_handle` points to a live ref-counted `ANativeWindow` guarded by `guard`.
                    let surface = unsafe { instance.create_surface_unsafe(make_raw_target()) }
                        .map_err(|e| format!("re-attach create_surface_unsafe failed: {e}"))?;
                    let caps = surface.get_capabilities(&adapter);
                    log_android(
                        LogLevel::Info,
                        &format!(
                            "re-attach caps: formats={:?}, alpha_modes={:?}, present_modes={:?}",
                            caps.formats, caps.alpha_modes, caps.present_modes
                        ),
                    );
                    let mut sel = select_surface_format(&caps.formats)
                        .ok_or_else(|| "no compatible Android swapchain format on re-attach".to_string())?;
                    if sel.format != resident_format {
                        if caps.formats.contains(&resident_format) {
                            sel.format = resident_format;
                            sel.output_needs_srgb_encode = !resident_format.has_srgb_suffix();
                        } else {
                            return Err(format!(
                                "re-attached surface lacks resident format {:?}",
                                resident_format
                            ));
                        }
                    }
                    let cfg = Self::build_surface_config(&device, &caps, sel, width, height);
                    let info = adapter.get_info();
                    let tag = match info.backend {
                        Backend::Vulkan => "Vulkan".to_string(),
                        Backend::Gl => "GLES".to_string(),
                        other => format!("{other:?}"),
                    };
                    log_android(
                        LogLevel::Info,
                        &format!(
                            "surface.configure (re-attach): backend={tag} size={}x{} format={:?} srgb_encode={} alpha={:?} present={:?}",
                            cfg.width, cfg.height, cfg.format, sel.output_needs_srgb_encode, cfg.alpha_mode, cfg.present_mode
                        ),
                    );
                    surface.configure(&device, &cfg);
                    Ok((surface, cfg, sel, tag))
                }));
                match reattach_res {
                    Ok(Ok(ok)) => ok,
                    Ok(Err(msg)) => {
                        log_android(LogLevel::Error, &msg);
                        self.set_backend_info(format!("Err: {msg}"));
                        return Err(msg);
                    }
                    Err(_) => {
                        let msg = "re-attach panicked inside wgpu surface.configure".to_string();
                        log_android(LogLevel::Error, &msg);
                        self.set_backend_info(format!("Err: {msg}"));
                        return Err(msg);
                    }
                }
            } else {
                let attempts: &[(&str, Backends, bool)] = &[
                    ("Vulkan+GL", Backends::VULKAN | Backends::GL, false),
                    ("Vulkan", Backends::VULKAN, false),
                    ("Vulkan-Fallback", Backends::VULKAN, true),
                    ("GLES", Backends::GL, false),
                    ("GLES-Fallback", Backends::GL, true),
                ];
                let mut init_ok = None;
                let mut last_err = String::new();

                for &(attempt_label, backends, force_fallback) in attempts {
                    let attempt_res = panic::catch_unwind(AssertUnwindSafe(|| -> Result<_, String> {
                        let instance = Instance::new(InstanceDescriptor {
                            backends,
                            flags: InstanceFlags::default(),
                            ..InstanceDescriptor::new_without_display_handle()
                        });
                        // SAFETY: `raw_window_handle` points to a live ref-counted `ANativeWindow` guarded by `guard`.
                        let surface = unsafe { instance.create_surface_unsafe(make_raw_target()) }
                            .map_err(|e| format!("{attempt_label} create_surface failed: {e}"))?;
                        let adapter = pollster::block_on(instance.request_adapter(
                            &RequestAdapterOptions {
                                power_preference: PowerPreference::HighPerformance,
                                compatible_surface: Some(&surface),
                                force_fallback_adapter: force_fallback,
                                apply_limit_buckets: false,
                            },
                        ))
                        .map_err(|e| format!("{attempt_label} request_adapter failed: {e}"))?;

                        let info = adapter.get_info();
                        let caps = surface.get_capabilities(&adapter);
                        log_android(
                            LogLevel::Info,
                            &format!(
                                "attempt {attempt_label}: adapter='{}' backend={:?} type={:?} driver='{}' formats={:?} alpha_modes={:?}",
                                info.name, info.backend, info.device_type, info.driver, caps.formats, caps.alpha_modes
                            ),
                        );
                        let selection = select_surface_format(&caps.formats)
                            .ok_or_else(|| format!("{attempt_label} no compatible swapchain format"))?;
                        let (device, queue) = Self::request_android_device(&adapter, attempt_label)
                            .map_err(|e| format!("{attempt_label} {e}"))?;
                        let (tier, engine, offscreen_engine) = Self::build_engines_for_surface(
                            &device,
                            &queue,
                            &adapter,
                            selection.format,
                            attempt_label,
                        )?;

                        let cfg = Self::build_surface_config(&device, &caps, selection, width, height);
                        let tag = match info.backend {
                            Backend::Vulkan => "Vulkan".to_string(),
                            Backend::Gl => "GLES".to_string(),
                            other => format!("{other:?}"),
                        };
                        log_android(
                            LogLevel::Info,
                            &format!(
                                "surface.configure: backend={tag} size={}x{} format={:?} srgb_encode={} alpha={:?} present={:?}",
                                cfg.width, cfg.height, cfg.format, selection.output_needs_srgb_encode, cfg.alpha_mode, cfg.present_mode
                            ),
                        );
                        surface.configure(&device, &cfg);
                        Ok((
                            instance,
                            adapter,
                            device,
                            queue,
                            tier,
                            engine,
                            offscreen_engine,
                            surface,
                            cfg,
                            selection,
                            tag,
                        ))
                    }));

                    match attempt_res {
                        Ok(Ok(bundle)) => {
                            init_ok = Some(bundle);
                            break;
                        }
                        Ok(Err(e)) => {
                            last_err = e;
                            log_android(LogLevel::Warn, &last_err);
                        }
                        Err(_) => {
                            last_err = format!("{attempt_label} panicked inside wgpu");
                            log_android(LogLevel::Error, &last_err);
                        }
                    }
                }

                let Some((
                    instance,
                    adapter,
                    device,
                    queue,
                    tier,
                    engine,
                    offscreen_engine,
                    surface,
                    cfg,
                    selection,
                    tag,
                )) = init_ok
                else {
                    let short: String = last_err.chars().take(160).collect();
                    log_android(
                        LogLevel::Error,
                        &format!("all Android surface backend attempts failed: {last_err}"),
                    );
                    self.set_backend_info(format!("AttachErr: {short}"));
                    return Err(last_err);
                };

                let mut res_guard = self
                    .resident
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                res_guard.surface_instance = Some(instance);
                res_guard.surface_adapter = Some(adapter);
                res_guard.device_and_queue = Some((
                    device,
                    queue,
                    TierState {
                        tier,
                        resolve_format: selection.format,
                        engine,
                        offscreen_engine,
                        loaded_surface_asset_id: "proc_sphere".to_string(),
                        loaded_offscreen_asset_id: "proc_sphere".to_string(),
                    },
                ));
                (surface, cfg, selection, tag)
            };

        {
            let mut res_guard = self
                .resident
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            res_guard.first_frame_logged = false;
        }

        let mut surf_guard = self
            .active_surface
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        drop(surf_guard.take());
        *surf_guard = Some(ActiveSurface {
            surface,
            config,
            selection,
            _window_guard: guard,
        });
        drop(surf_guard);
        self.set_backend_info(backend_label);
        self.mark_dirty();
        Ok(())
    }

    pub fn resize_surface(&self, width: u32, height: u32) {
        let mut res = match self.resident.lock() {
            Ok(g) => g,
            Err(_) => {
                log_android(LogLevel::Error, "resize_surface: resident lock poisoned");
                return;
            }
        };
        let Some((device, _, _)) = res.device_and_queue.as_ref() else {
            log_android(
                LogLevel::Warn,
                &format!("resize_surface({width}x{height}) skipped: no resident device"),
            );
            return;
        };
        let max_dim = device.limits().max_texture_dimension_2d.max(64);
        let w = width.clamp(64, max_dim);
        let h = height.clamp(64, max_dim);
        if let Ok(mut surf_opt) = self.active_surface.lock() {
            if let Some(active) = surf_opt.as_mut() {
                active.config.width = w;
                active.config.height = h;
                active.surface.configure(device, &active.config);
                log_android(
                    LogLevel::Info,
                    &format!("resize_surface configured {w}x{h} (requested {width}x{height})"),
                );
                drop(surf_opt);
                res.first_frame_logged = false;
                drop(res);
                self.mark_dirty();
            } else {
                log_android(
                    LogLevel::Warn,
                    &format!("resize_surface({width}x{height}) skipped: active_surface is None"),
                );
            }
        }
    }

    pub fn render_if_dirty(&self, dpr: f32) -> Result<bool, String> {
        let should_draw = {
            let mut dirty = self.dirty.lock().map_err(|_| "dirty lock poisoned")?;
            if !*dirty {
                return Ok(false);
            }
            *dirty = false;
            true
        };
        if !should_draw {
            return Ok(false);
        }

        let mut res = self.resident.lock().map_err(|_| "resident lock poisoned")?;
        let first_frame_logged = res.first_frame_logged;
        let Some((device, queue, tier_state)) = res.device_and_queue.as_mut() else {
            log_android(
                LogLevel::Debug,
                "render_if_dirty: resident device_and_queue is None",
            );
            self.mark_dirty();
            return Ok(false);
        };
        let mut surf_guard = self
            .active_surface
            .lock()
            .map_err(|_| "surface lock poisoned")?;
        let Some(active) = surf_guard.as_mut() else {
            log_android(
                LogLevel::Debug,
                "render_if_dirty: active_surface is None",
            );
            self.mark_dirty();
            return Ok(false);
        };

        let frame = match active.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(f) => f,
            CurrentSurfaceTexture::Suboptimal(f) => {
                log_android(LogLevel::Warn, "get_current_texture returned Suboptimal");
                f
            }
            CurrentSurfaceTexture::Timeout => {
                log_android(LogLevel::Warn, "get_current_texture returned Timeout");
                self.mark_dirty();
                return Ok(false);
            }
            CurrentSurfaceTexture::Occluded => {
                log_android(LogLevel::Debug, "get_current_texture returned Occluded");
                self.mark_dirty();
                return Ok(false);
            }
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => {
                log_android(
                    LogLevel::Warn,
                    "get_current_texture Outdated/Lost -> reconfiguring surface",
                );
                active.surface.configure(device, &active.config);
                match active.surface.get_current_texture() {
                    CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => f,
                    other => {
                        log_android(
                            LogLevel::Error,
                            &format!("get_current_texture retry failed: {other:?}"),
                        );
                        self.mark_dirty();
                        return Ok(false);
                    }
                }
            }
            CurrentSurfaceTexture::Validation => {
                let msg = "surface validation error in get_current_texture".to_string();
                log_android(LogLevel::Error, &msg);
                return Err(msg);
            }
        };

        let st = self.state.lock().map_err(|_| "state lock poisoned")?;
        let gizmo_pair = self.build_gizmo_pair(st.state());
        if let Ok(cm) = self.cached_mesh.lock() {
            Self::sync_engine_mesh(
                &mut tier_state.engine,
                &mut tier_state.loaded_surface_asset_id,
                &cm,
            );
        }
        let clean_dpr = if dpr.is_finite() {
            dpr.clamp(1.0, 4.0)
        } else {
            1.0
        };
        let draw_w = active.config.width;
        let draw_h = active.config.height;
        let asset_id = tier_state.loaded_surface_asset_id.clone();
        let view = frame.texture.create_view(&TextureViewDescriptor::default());
        tier_state
            .engine
            .render_full_to_view(
                st.state(),
                None,
                gizmo_pair.as_ref().map(|(f, b)| (f, b)),
                &view,
                draw_w,
                draw_h,
                clean_dpr,
                active.selection.output_needs_srgb_encode,
            )
            .map_err(|e| {
                let msg = e.to_string();
                log_android(LogLevel::Error, &format!("render_full_to_view failed: {msg}"));
                msg
            })?;
        drop(st);
        drop(surf_guard);
        queue.present(frame);
        if !first_frame_logged {
            res.first_frame_logged = true;
            log_android(
                LogLevel::Info,
                &format!(
                    "presented surface frame {}x{} dpr={clean_dpr:.2} asset={asset_id}",
                    draw_w, draw_h
                ),
            );
        }
        Ok(true)
    }
}

fn new_java_string(env: &mut JNIEnv<'_>, text: &str) -> jstring {
    match env.new_string(text) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeCreate(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jlong {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let engine = match AndroidEngineHandle::new_host_or_gpu(false) {
            Ok(e) => e,
            Err(err) => {
                log_android(LogLevel::Error, &format!("nativeCreate failed: {err}"));
                return 0;
            }
        };
        let id = register_handle(engine).unwrap_or(0);
        log_android(LogLevel::Info, &format!("nativeCreate -> handle={id}"));
        id
    }))
    .unwrap_or_else(|_| {
        log_android(LogLevel::Error, "nativeCreate panicked");
        0
    })
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeDestroy(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(engine) = remove_handle(handle) {
            log_android(LogLevel::Info, &format!("nativeDestroy handle={handle}"));
            engine.detach_surface_sync();
            drop(engine);
        } else {
            log_android(
                LogLevel::Warn,
                &format!("nativeDestroy ignored invalid handle={handle}"),
            );
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeAttachSurface(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    _handle: jlong,
    _surface: JObject<'_>,
    _width: jint,
    _height: jint,
) -> jboolean {
    #[cfg(target_os = "android")]
    {
        return panic::catch_unwind(AssertUnwindSafe(|| {
            let Some(engine) = lookup_handle(_handle) else {
                log_android(
                    LogLevel::Error,
                    &format!("nativeAttachSurface: invalid handle={_handle}"),
                );
                return JNI_FALSE;
            };
            if _surface.is_null() {
                log_android(LogLevel::Error, "nativeAttachSurface: null Surface jobject");
                engine.set_backend_info("AttachErr: null Surface");
                return JNI_FALSE;
            }
            let raw_env = _env.get_native_interface();
            // SAFETY: Checked `_surface` is non-null Android `Surface` jobject passed across JNI.
            let window =
                unsafe { ndk_sys::ANativeWindow_fromSurface(raw_env.cast(), _surface.as_raw().cast()) };
            if window.is_null() {
                log_android(
                    LogLevel::Error,
                    "nativeAttachSurface: ANativeWindow_fromSurface returned null",
                );
                engine.set_backend_info("AttachErr: null ANativeWindow");
                return JNI_FALSE;
            }
            let w = u32::try_from(_width.max(1)).unwrap_or(1);
            let h = u32::try_from(_height.max(1)).unwrap_or(1);
            match engine.attach_android_surface(window, w, h) {
                Ok(()) => JNI_TRUE,
                Err(e) => {
                    log_android(LogLevel::Error, &format!("nativeAttachSurface failed: {e}"));
                    JNI_FALSE
                }
            }
        }))
        .unwrap_or_else(|_| {
            log_android(LogLevel::Error, "nativeAttachSurface panicked");
            JNI_FALSE
        });
    }
    #[cfg(not(target_os = "android"))]
    {
        JNI_FALSE
    }
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeResizeSurface(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    width: jint,
    height: jint,
) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(engine) = lookup_handle(handle) {
            let w = u32::try_from(width.max(1)).unwrap_or(1);
            let h = u32::try_from(height.max(1)).unwrap_or(1);
            engine.resize_surface(w, h);
        } else {
            log_android(
                LogLevel::Warn,
                &format!("nativeResizeSurface: invalid handle={handle}"),
            );
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeDetachSurface(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(engine) = lookup_handle(handle) {
            engine.detach_surface_sync();
        } else {
            log_android(
                LogLevel::Warn,
                &format!("nativeDetachSurface: invalid handle={handle}"),
            );
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeSetStateJson(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    state_json: JString<'_>,
) -> jboolean {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            log_android(
                LogLevel::Error,
                &format!("nativeSetStateJson: invalid handle={handle}"),
            );
            return JNI_FALSE;
        };
        if state_json.is_null() {
            log_android(LogLevel::Error, "nativeSetStateJson: null stateJson");
            return JNI_FALSE;
        }
        let json_str = match env.get_string(&state_json) {
            Ok(s) => s,
            Err(e) => {
                log_android(
                    LogLevel::Error,
                    &format!("nativeSetStateJson: get_string failed: {e}"),
                );
                return JNI_FALSE;
            }
        };
        let text: String = json_str.into();
        match engine.set_state_json(&text) {
            Ok(()) => JNI_TRUE,
            Err(e) => {
                log_android(LogLevel::Error, &format!("nativeSetStateJson failed: {e}"));
                JNI_FALSE
            }
        }
    }))
    .unwrap_or_else(|_| {
        log_android(LogLevel::Error, "nativeSetStateJson panicked");
        JNI_FALSE
    })
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeExportStateJson(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
) -> jstring {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return std::ptr::null_mut();
        };
        match engine.export_state_json() {
            Ok(json) => new_java_string(&mut env, &json),
            Err(_) => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeOrbitCamera(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    delta_yaw_deg: jfloat,
    delta_pitch_deg: jfloat,
) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(engine) = lookup_handle(handle) {
            if let Err(e) = engine.orbit_camera(delta_yaw_deg, delta_pitch_deg) {
                log_android(LogLevel::Warn, &format!("nativeOrbitCamera: {e}"));
            }
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeZoomCamera(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    delta_distance: jfloat,
) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(engine) = lookup_handle(handle) {
            if let Err(e) = engine.zoom_camera(delta_distance) {
                log_android(LogLevel::Warn, &format!("nativeZoomCamera: {e}"));
            }
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativePanCamera(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    dx: jfloat,
    dy: jfloat,
) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(engine) = lookup_handle(handle) {
            if let Err(e) = engine.pan_camera(dx, dy) {
                log_android(LogLevel::Warn, &format!("nativePanCamera: {e}"));
            }
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeOrbitKeyLight(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    delta_az_deg: jfloat,
    delta_el_deg: jfloat,
) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(engine) = lookup_handle(handle) {
            if let Err(e) = engine.orbit_key_light(delta_az_deg, delta_el_deg) {
                log_android(LogLevel::Warn, &format!("nativeOrbitKeyLight: {e}"));
            }
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeGizmoPointerDown(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    x_logical: jfloat,
    y_logical: jfloat,
    view_w: jfloat,
    view_h: jfloat,
    place_highlight: jboolean,
) -> jint {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return -1;
        };
        engine.gizmo_pointer_down(
            x_logical,
            y_logical,
            view_w,
            view_h,
            place_highlight == JNI_TRUE,
        )
    }))
    .unwrap_or(-1)
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeGizmoPointerMove(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    x_logical: jfloat,
    y_logical: jfloat,
    view_w: jfloat,
    view_h: jfloat,
    place_highlight: jboolean,
) -> jboolean {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return JNI_FALSE;
        };
        if engine.gizmo_pointer_move(
            x_logical,
            y_logical,
            view_w,
            view_h,
            place_highlight == JNI_TRUE,
        ) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    }))
    .unwrap_or(JNI_FALSE)
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeGizmoPointerUp(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
) -> jboolean {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return JNI_FALSE;
        };
        if engine.gizmo_pointer_up() {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    }))
    .unwrap_or(JNI_FALSE)
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeGizmoPlaceHighlight(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    x_logical: jfloat,
    y_logical: jfloat,
    view_w: jfloat,
    view_h: jfloat,
) -> jboolean {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return JNI_FALSE;
        };
        if engine.gizmo_place_highlight(x_logical, y_logical, view_w, view_h) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    }))
    .unwrap_or(JNI_FALSE)
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeGizmoTickFade(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    dt_ms: jfloat,
) -> jboolean {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return JNI_FALSE;
        };
        if engine.gizmo_tick_fade(dt_ms) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    }))
    .unwrap_or(JNI_FALSE)
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeUndo(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
) -> jboolean {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return JNI_FALSE;
        };
        if engine.undo() { JNI_TRUE } else { JNI_FALSE }
    }))
    .unwrap_or(JNI_FALSE)
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeRedo(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
) -> jboolean {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return JNI_FALSE;
        };
        if engine.redo() { JNI_TRUE } else { JNI_FALSE }
    }))
    .unwrap_or(JNI_FALSE)
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeCameraSlotSave(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    slot_idx: jint,
) -> jboolean {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return JNI_FALSE;
        };
        let Ok(idx) = usize::try_from(slot_idx) else {
            return JNI_FALSE;
        };
        if engine.camera_slot_save(idx) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    }))
    .unwrap_or(JNI_FALSE)
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeCameraSlotRecall(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    slot_idx: jint,
) -> jboolean {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return JNI_FALSE;
        };
        let Ok(idx) = usize::try_from(slot_idx) else {
            return JNI_FALSE;
        };
        if engine.camera_slot_recall(idx) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    }))
    .unwrap_or(JNI_FALSE)
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeRenderPngBytes(
    env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    width_px: jint,
    height_px: jint,
    transparent_bg: jboolean,
) -> jbyteArray {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return std::ptr::null_mut();
        };
        let w = u32::try_from(width_px.max(64)).unwrap_or(512);
        let h = u32::try_from(height_px.max(64)).unwrap_or(512);
        let Ok(bytes) = engine.render_png_bytes(w, h, transparent_bg == JNI_TRUE) else {
            return std::ptr::null_mut();
        };
        match env.byte_array_from_slice(&bytes) {
            Ok(arr) => arr.into_raw(),
            Err(_) => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativePickPixel(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    x_px: jint,
    y_px: jint,
    view_w: jint,
    view_h: jint,
) -> jstring {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return std::ptr::null_mut();
        };
        let json = engine.pick_pixel_json(
            u32::try_from(x_px.max(0)).unwrap_or(0),
            u32::try_from(y_px.max(0)).unwrap_or(0),
            u32::try_from(view_w.max(1)).unwrap_or(1),
            u32::try_from(view_h.max(1)).unwrap_or(1),
        );
        new_java_string(&mut env, &json)
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeRenderToRgba8(
    env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    width: jint,
    height: jint,
    dpr: jfloat,
) -> jbyteArray {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            log_android(
                LogLevel::Error,
                &format!("nativeRenderToRgba8: invalid handle={handle}"),
            );
            return std::ptr::null_mut();
        };
        let Ok(w) = u32::try_from(width) else {
            log_android(
                LogLevel::Error,
                &format!("nativeRenderToRgba8: invalid width={width}"),
            );
            return std::ptr::null_mut();
        };
        let Ok(h) = u32::try_from(height) else {
            log_android(
                LogLevel::Error,
                &format!("nativeRenderToRgba8: invalid height={height}"),
            );
            return std::ptr::null_mut();
        };
        if w == 0 || h == 0 {
            log_android(
                LogLevel::Error,
                &format!("nativeRenderToRgba8: zero dimension {w}x{h}"),
            );
            return std::ptr::null_mut();
        }
        let bytes = match engine.render_to_rgba8(w, h, dpr) {
            Ok(b) => b,
            Err(e) => {
                log_android(
                    LogLevel::Error,
                    &format!("nativeRenderToRgba8({w}x{h}) failed: {e}"),
                );
                return std::ptr::null_mut();
            }
        };
        match env.byte_array_from_slice(&bytes) {
            Ok(arr) => arr.into_raw(),
            Err(e) => {
                log_android(
                    LogLevel::Error,
                    &format!("nativeRenderToRgba8 byte_array_from_slice failed: {e}"),
                );
                std::ptr::null_mut()
            }
        }
    }))
    .unwrap_or_else(|_| {
        log_android(LogLevel::Error, "nativeRenderToRgba8 panicked");
        std::ptr::null_mut()
    })
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeGetBackendInfo(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
) -> jstring {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return new_java_string(&mut env, "InvalidHandle");
        };
        let info = engine.backend_info();
        new_java_string(&mut env, &info)
    }))
    .unwrap_or_else(|_| {
        log_android(LogLevel::Error, "nativeGetBackendInfo panicked");
        std::ptr::null_mut()
    })
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeRenderIfDirty(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    dpr: jfloat,
) -> jboolean {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            log_android(
                LogLevel::Warn,
                &format!("nativeRenderIfDirty: invalid handle={handle}"),
            );
            return JNI_FALSE;
        };
        match engine.render_if_dirty(dpr) {
            Ok(true) => JNI_TRUE,
            Ok(false) => JNI_FALSE,
            Err(e) => {
                log_android(LogLevel::Error, &format!("nativeRenderIfDirty failed: {e}"));
                JNI_FALSE
            }
        }
    }))
    .unwrap_or_else(|_| {
        log_android(LogLevel::Error, "nativeRenderIfDirty panicked");
        JNI_FALSE
    })
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeExportPresetJson(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    name: JString<'_>,
) -> jstring {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return std::ptr::null_mut();
        };
        if name.is_null() {
            return std::ptr::null_mut();
        }
        let Ok(name_jstr) = env.get_string(&name) else {
            return std::ptr::null_mut();
        };
        let clean_name: String = name_jstr.into();
        match engine.export_preset_json(&clean_name) {
            Ok(json) => new_java_string(&mut env, &json),
            Err(e) => {
                log_android(
                    LogLevel::Error,
                    &format!("nativeExportPresetJson failed: {e}"),
                );
                std::ptr::null_mut()
            }
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_heliodon_app_jni_FormCoreBridge_nativeImportPresetJson(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    preset_json: JString<'_>,
) -> jstring {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(engine) = lookup_handle(handle) else {
            return std::ptr::null_mut();
        };
        if preset_json.is_null() {
            return std::ptr::null_mut();
        }
        let Ok(json_jstr) = env.get_string(&preset_json) else {
            return std::ptr::null_mut();
        };
        let raw: String = json_jstr.into();
        match engine.import_preset_json(&raw) {
            Ok(updated_state_json) => new_java_string(&mut env, &updated_state_json),
            Err(e) => {
                log_android(
                    LogLevel::Error,
                    &format!("nativeImportPresetJson failed: {e}"),
                );
                std::ptr::null_mut()
            }
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn host_state_orbit_preset_roundtrip_and_opaque_handle_safety() {
        assert!(lookup_handle(0).is_none());
        assert!(lookup_handle(-1).is_none());

        let engine = AndroidEngineHandle::new_host_or_gpu(false).expect("engine handle");
        let id = register_handle(engine).expect("positive handle id");
        assert!(id > 0);
        let borrowed = lookup_handle(id).expect("live handle");
        assert!(borrowed.set_state_json("not json").is_err());

        borrowed.orbit_key_light(20.0, -10.0).expect("orbit key");
        borrowed.orbit_camera(15.0, 200.0).expect("orbit camera");
        let preset_json = borrowed.export_preset_json("Android Study").expect("export preset");
        let applied_json = borrowed.import_preset_json(&preset_json).expect("import preset");
        let parsed = HeliodonState::from_json_str(&applied_json).expect("valid state");
        assert_eq!(parsed.camera.pitch_deg, 85.0);

        // Wave 2 Android gizmo, place-highlight, camera slot & PNG share tests
        assert!(borrowed.camera_slot_save(0));
        borrowed.orbit_camera(25.0, -10.0).expect("orbit");
        assert!(borrowed.camera_slot_recall(0));
        assert!(borrowed.gizmo_place_highlight(220.0, 180.0, 400.0, 400.0));
        assert!(borrowed.undo());
        assert!(borrowed.redo());
        for _ in 0..8 {
            let _ = borrowed.gizmo_tick_fade(30.0);
        }
        assert!(!borrowed.gizmo_tick_fade(30.0));

        let png = borrowed.render_png_bytes(128, 128, true).expect("png share bytes");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let _ = Cursor::new(&png);

        drop(borrowed);

        let removed = remove_handle(id).expect("removed handle");
        removed.detach_surface_sync();
        drop(removed);
        assert!(lookup_handle(id).is_none());
    }

    #[test]
    fn zoom_pan_builtin_models_and_offscreen_rgba8_fallback_work() {
        let engine = AndroidEngineHandle::new_host_or_gpu(false).expect("engine");
        assert_eq!(engine.backend_info(), "Init");

        // Zoom clamping & lock behavior
        engine.zoom_camera(-10.0).expect("zoom in");
        let st1 = HeliodonState::from_json_str(&engine.export_state_json().unwrap()).unwrap();
        assert_eq!(st1.camera.distance, 1.5);
        engine.zoom_camera(50.0).expect("zoom out");
        let st2 = HeliodonState::from_json_str(&engine.export_state_json().unwrap()).unwrap();
        assert_eq!(st2.camera.distance, 14.0);

        // Pan clamping & camera-right/up plane
        engine.pan_camera(1.0, -0.5).expect("pan");
        let st3 = HeliodonState::from_json_str(&engine.export_state_json().unwrap()).unwrap();
        assert!((st3.camera.target[0] - 1.0).abs() < 1e-4);
        assert!((st3.camera.target[1] - (-0.5)).abs() < 1e-4);
        engine.pan_camera(10.0, 10.0).expect("pan clamp");
        let st4 = HeliodonState::from_json_str(&engine.export_state_json().unwrap()).unwrap();
        assert_eq!(st4.camera.target[0], 2.5);
        assert_eq!(st4.camera.target[1], 2.5);

        // Respect camera.locked
        let mut locked = st4.clone();
        locked.camera.locked = true;
        engine
            .set_state_json(&locked.to_json_string().unwrap())
            .expect("set locked state");
        engine.zoom_camera(-5.0).expect("locked zoom no-op");
        engine.pan_camera(-2.0, -2.0).expect("locked pan no-op");
        let st5 = HeliodonState::from_json_str(&engine.export_state_json().unwrap()).unwrap();
        assert_eq!(st5.camera.distance, 14.0);
        assert_eq!(st5.camera.target, [2.5, 2.5, 0.0]);

        // Reset camera & switch to embedded model1 via state + preset import
        let mut model_state = HeliodonState::default();
        model_state.asset.asset_id = "model1".to_string();
        engine
            .set_state_json(&model_state.to_json_string().unwrap())
            .expect("set model1");
        assert_eq!(engine.cached_mesh.lock().unwrap().asset_id, "model1");
        assert!(!engine.cached_mesh.lock().unwrap().vertices.is_empty());

        let preset_json = engine.export_preset_json("Model1 Study").unwrap();
        // Switch away then import preset back to model1
        let mut box_state = HeliodonState::default();
        box_state.asset.asset_id = "proc_box".to_string();
        engine
            .set_state_json(&box_state.to_json_string().unwrap())
            .unwrap();
        assert_eq!(engine.cached_mesh.lock().unwrap().asset_id, "proc_box");
        engine.import_preset_json(&preset_json).expect("import model1 preset");
        assert_eq!(engine.cached_mesh.lock().unwrap().asset_id, "model1");

        // Offscreen RGBA8 fallback with gizmos
        let rgba8 = engine.render_to_rgba8(160, 120, 2.0).expect("offscreen rgba8");
        assert_eq!(rgba8.len(), 160 * 120 * 4);
        assert_eq!(engine.backend_info(), "Offscreen");
        // Verify rendered output is non-black (has non-zero RGB channels)
        let has_lit_pixels = rgba8.chunks_exact(4).any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20);
        assert!(has_lit_pixels, "offscreen render should not be pure black");
    }

    #[test]
    fn detach_surface_sync_survives_poisoned_mutex() {
        let engine = Arc::new(AndroidEngineHandle::new_host_or_gpu(false).expect("engine"));
        let cloned = Arc::clone(&engine);
        let _ = std::thread::spawn(move || {
            let _g = cloned.active_surface.lock().unwrap();
            panic!("simulate panic while holding active_surface");
        })
        .join();
        // Must recover cleanly and never deadlock/panic on onSurfaceDestroyed
        engine.detach_surface_sync();
    }
}
