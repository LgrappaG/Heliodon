//! `crates/formcore-ffi` — C99 ABI (`contracts/formcore.h`) for Windows Krita & C hosts.
//!
//! Every `extern "C"` entrypoint executes inside `std::panic::catch_unwind` and communicates
//! with a dedicated event-driven GPU render thread via a double-buffered RGBA8 mailbox.

use std::collections::HashMap;
use std::ffi::{c_char, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use formcore::capability::SurfaceTargetProfile;
use formcore::color::{hex_to_linear_rgb, linear_rgb_to_srgb_u8, srgb_u8_to_hex};
use formcore::hand_rig::{
    apply_finger_drag, HandFinger, HandPoseState, HandRigSkeleton,
};
use formcore::procedural::generate_procedural;
use formcore::state::{
    is_valid_logical_asset_id, sanitize_asset_id, spherical_to_dir, GoboMode, HandSocketKind,
    HdriSource, LightColorMode, LightEntry, LightKind, MaterialPreset, PerspectiveGridMode,
    ProjectionMode, RefViewMode, SourceApp, TonemapMode, TransformToolMode, ValueMode,
    MAX_SCENE_SLOTS,
};
use formcore::storage::{
    apply_preset_to_state, default_heliodon_data_dir, HandPoseStore, PresetCategory, PresetFile,
    PresetSourceApp, PresetStore, SessionSync,
};
use formcore::uniforms::GizmoUniforms;
use formcore::{
    analyze_ref_photo_lighting_and_value, build_gobo_mip_chain_from_png,
    build_matcap_mip_chain_from_png, decode_ref_photo_png, downscale_rgba8_max_dim,
    encode_rgba8_png, encode_rgba8_png_with_state, estimate_key_direction_from_pins,
    parse_png_heliodon_state_with_fallback, pick_pixel_from_rgba8, pick_scene_slot,
    prepare_ref_photo_rgba8, sample_canvas_rgba8, CpuTextureMipChain, FormCoreEngine, FormMesh,
    GizmoController, HeadlessConfig, HeliodonState, StateController,
};
use formcore_io::{
    build_skinned_matrices, import_gltf::load_gltf_slice_full, import_mesh_from_file,
    load_asset_from_manifest, load_builtin_shared, load_radiance_hdr, AssetManifest, HdrImage,
    MeshOptimizationBudget, RigBoneMap, RigRegion,
};

pub const FC_ABI_VERSION: u32 = 1;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FcStatus {
    Ok = 0,
    ErrNullPtr = 1,
    ErrInvalidArg = 2,
    ErrInvalidUtf8 = 3,
    ErrJsonParse = 4,
    ErrGpuInit = 5,
    ErrAssetNotFound = 6,
    ErrIo = 7,
    ErrBufferTooSmall = 8,
    ErrUnsupported = 9,
    ErrPanicCaught = -99,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct FcFrameInfo {
    pub frame_seq: u64,
    pub width_px: u32,
    pub height_px: u32,
    pub stride_bytes: u32,
    pub tier_level: u32,
    pub has_new_frame: bool,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct FcCanvasSample {
    pub key_rgba: [u8; 4],
    pub mid_rgba: [u8; 4],
    pub shadow_rgba: [u8; 4],
    pub estimated_kelvin: u32,
    pub applied_to_rig: bool,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct FcPickedPixel {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
    pub oklab_l_pct: f32,
    pub h_deg: f32,
    pub s_pct: f32,
    pub l_pct: f32,
    pub hex: [c_char; 8],
    pub valid: bool,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct FcGizmoHoverInfo {
    pub hovered_light_idx: i32,
    pub selected_light_idx: i32,
    pub dragging_light_idx: i32,
    pub kind: u32,
    pub kelvin: u32,
    pub intensity_pct: u32,
    pub screen_x: f32,
    pub screen_y: f32,
    pub occluded: bool,
    pub visible: bool,
}

type AsyncSnapResult = Result<Vec<u8>, (FcStatus, String)>;

#[derive(Clone)]
enum PendingTexOp {
    Upload(CpuTextureMipChain),
    Clear,
}

#[derive(Clone)]
enum PendingRefPhotoOp {
    Upload {
        width: u32,
        height: u32,
        rgba8: Vec<u8>,
    },
    Clear,
}

#[derive(Clone)]
enum PendingSlotOp {
    SetMesh {
        mesh: Arc<FormMesh>,
        hand_rig: Option<Arc<HandRigSkeleton>>,
    },
    Clear,
}

#[derive(Clone, Copy)]
enum SnapshotKind {
    SinglePng,
    SinglePngWithState,
    ContactSheetPng,
    ContactSheetRgba,
}

struct SnapshotRequest {
    kind: SnapshotKind,
    state: HeliodonState,
    width: u32,
    height: u32,
    dpr: f32,
    transparent_bg: bool,
    skin_override: Option<formcore::uniforms::SkinningUniforms>,
    pending_mesh: Option<Arc<FormMesh>>,
    pending_slot_ops: [Option<PendingSlotOp>; MAX_SCENE_SLOTS],
    pending_hdri: Option<HdrImage>,
    pending_gobo: Option<PendingTexOp>,
    pending_matcap: Option<PendingTexOp>,
    async_job_id: Option<u64>,
    reply: Option<mpsc::Sender<AsyncSnapResult>>,
}

struct SharedState {
    controller: StateController,
    preset_store: PresetStore,
    hand_pose_store: HandPoseStore,
    session_sync: SessionSync,
    manifest: AssetManifest,
    user_assets_dir: PathBuf,
    loaded_user_assets: Vec<String>,
    rig_map: Option<RigBoneMap>,
    cached_mesh: Arc<FormMesh>,
    slot_meshes: [Option<Arc<FormMesh>>; MAX_SCENE_SLOTS],
    slot_hand_rigs: [Option<Arc<HandRigSkeleton>>; MAX_SCENE_SLOTS],
    pending_mesh: Option<Arc<FormMesh>>,
    pending_slot_ops: [Option<PendingSlotOp>; MAX_SCENE_SLOTS],
    pending_hdri: Option<HdrImage>,
    pending_gobo: Option<PendingTexOp>,
    pending_matcap: Option<PendingTexOp>,
    pending_ref_photo: Option<PendingRefPhotoOp>,
    ref_photo_preview: Option<(u32, u32, Vec<u8>)>,
    gizmo: GizmoController,
    active_transform_axis: Option<u8>,
    prev_sample_state: Option<HeliodonState>,
    width_px: u32,
    height_px: u32,
    max_texture_dim: u32,
    dpr: f32,
    viewport_transparent: bool,
    render_requested: bool,
    snapshot_queue: Vec<SnapshotRequest>,
    worker_alive: bool,
    shutdown: bool,
}

#[derive(Default)]
struct FrameMailbox {
    frame_seq: u64,
    width_px: u32,
    height_px: u32,
    tier_level: u32,
    rgba8: Vec<u8>,
    has_new_frame: bool,
}

struct RenderShared {
    state: Mutex<SharedState>,
    wake: Condvar,
    mailbox: Mutex<FrameMailbox>,
    /// Leaf lock for last error message; always recovers from poison so diagnostics survive panics.
    last_error: Mutex<String>,
    /// Leaf lock for non-blocking `fc_snapshot_png_begin`/`poll` results (never lock `state` while held).
    async_snapshots: Mutex<HashMap<u64, Option<AsyncSnapResult>>>,
    next_snap_id: AtomicU64,
}

pub struct FcContext {
    shared: Arc<RenderShared>,
    worker: Option<JoinHandle<()>>,
}

fn set_last_error(shared: &RenderShared, msg: impl Into<String>) {
    let mut guard = shared
        .last_error
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = msg.into();
}

fn catch_status<F>(ctx: *const FcContext, f: F) -> FcStatus
where
    F: FnOnce() -> Result<(), (FcStatus, String)>,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(())) => FcStatus::Ok,
        Ok(Err((code, msg))) => {
            if !ctx.is_null() {
                // SAFETY: `ctx` was validated non-null by caller and lives until `fc_destroy`.
                let ctx_ref = unsafe { &*ctx };
                set_last_error(&ctx_ref.shared, msg);
            }
            code
        }
        Err(_) => {
            if !ctx.is_null() {
                // SAFETY: `ctx` was validated non-null by caller and lives until `fc_destroy`.
                let ctx_ref = unsafe { &*ctx };
                set_last_error(&ctx_ref.shared, "Rust panic caught at FFI boundary");
            }
            FcStatus::ErrPanicCaught
        }
    }
}

unsafe fn read_c_str<'a>(ptr: *const c_char) -> Result<&'a str, (FcStatus, String)> {
    if ptr.is_null() {
        return Err((FcStatus::ErrNullPtr, "null C string pointer".into()));
    }
    // SAFETY: Caller guarantees `ptr` points to a valid NUL-terminated C string.
    CStr::from_ptr(ptr)
        .to_str()
        .map_err(|_| (FcStatus::ErrInvalidUtf8, "invalid UTF-8 string".into()))
}

unsafe fn write_utf8_buf(
    text: &str,
    out_buf: *mut c_char,
    buf_len: usize,
    out_written: *mut usize,
) -> Result<(), (FcStatus, String)> {
    let bytes = text.as_bytes();
    let needed = bytes.len() + 1;
    if !out_written.is_null() {
        // SAFETY: `out_written` verified non-null.
        *out_written = bytes.len();
    }
    if out_buf.is_null() {
        return Err((FcStatus::ErrNullPtr, "null output buffer".into()));
    }
    if buf_len < needed {
        return Err((
            FcStatus::ErrBufferTooSmall,
            format!("buffer capacity {buf_len} < required {needed}"),
        ));
    }
    // SAFETY: `out_buf` has capacity >= `needed` and does not overlap `bytes`.
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf.cast::<u8>(), bytes.len());
    *out_buf.add(bytes.len()) = 0;
    Ok(())
}

struct WorkerAliveGuard(Arc<RenderShared>);

impl Drop for WorkerAliveGuard {
    fn drop(&mut self) {
        let mut drained = Vec::new();
        if let Ok(mut guard) = self.0.state.lock() {
            guard.worker_alive = false;
            drained = guard.snapshot_queue.drain(..).collect();
        }
        let mut async_map = self
            .0
            .async_snapshots
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for req in drained {
            let err = Err((FcStatus::ErrGpuInit, "render thread exited".into()));
            if let Some(job_id) = req.async_job_id {
                async_map.insert(job_id, Some(err));
            } else if let Some(tx) = req.reply {
                let _ = tx.send(err);
            }
        }
        for slot in async_map.values_mut() {
            if slot.is_none() {
                *slot = Some(Err((FcStatus::ErrGpuInit, "render thread exited".into())));
            }
        }
    }
}

fn complete_snapshot_ids(
    shared: &RenderShared,
    async_job_id: Option<u64>,
    reply: Option<mpsc::Sender<AsyncSnapResult>>,
    res: AsyncSnapResult,
) {
    if let Some(job_id) = async_job_id {
        let mut async_map = shared
            .async_snapshots
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        async_map.insert(job_id, Some(res));
    } else if let Some(tx) = reply {
        let _ = tx.send(res);
    }
}

type LoadedAssetArcs = (Arc<FormMesh>, Option<RigBoneMap>, Option<Arc<HandRigSkeleton>>);

fn load_asset_shared_fast(
    manifest: &AssetManifest,
    asset_id: &str,
    user_dir: &Path,
) -> Result<LoadedAssetArcs, (FcStatus, String)> {
    if matches!(
        asset_id,
        "model1" | "model2" | "model3" | "model4" | "model5" | "hand_right"
    ) {
        if let Ok(Some((mesh_arc, hand_rig_arc))) = load_builtin_shared(asset_id) {
            return Ok((mesh_arc, None, hand_rig_arc));
        }
    }
    let loaded = load_asset_from_manifest(manifest, asset_id, user_dir)
        .map_err(|e| (FcStatus::ErrAssetNotFound, e.to_string()))?;
    Ok((
        Arc::new(loaded.mesh),
        loaded.rig_map,
        loaded.hand_rig.map(Arc::new),
    ))
}

fn apply_pending_slot_ops_to_engine(
    engine: &mut FormCoreEngine,
    ops: &mut [Option<PendingSlotOp>; MAX_SCENE_SLOTS],
) -> Result<(), String> {
    for (slot_idx, op_slot) in ops.iter_mut().enumerate() {
        if let Some(op) = op_slot.take() {
            match op {
                PendingSlotOp::SetMesh { mesh, hand_rig } => {
                    engine
                        .set_slot_mesh_shared(slot_idx, mesh)
                        .map_err(|e| e.to_string())?;
                    engine.set_slot_hand_rig(slot_idx, hand_rig);
                }
                PendingSlotOp::Clear => {
                    engine.clear_slot_mesh(slot_idx);
                }
            }
        }
    }
    Ok(())
}

fn render_worker_loop(mut engine: FormCoreEngine, shared: Arc<RenderShared>) {
    let _alive_guard = WorkerAliveGuard(Arc::clone(&shared));
    let mut seq = 0_u64;
    let mut back_buf: Vec<u8> = Vec::new();
    loop {
        let (job_snapshot, render_job) = {
            let mut guard = match shared.state.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            while !guard.shutdown && !guard.render_requested && guard.snapshot_queue.is_empty() {
                guard = match shared.wake.wait(guard) {
                    Ok(g) => g,
                    Err(_) => return,
                };
            }
            if guard.shutdown {
                return;
            }
            let snap = if !guard.snapshot_queue.is_empty() {
                Some(guard.snapshot_queue.remove(0))
            } else {
                None
            };
            let render = if snap.is_none() && guard.render_requested {
                guard.render_requested = false;
                let state = guard.controller.state().clone();
                let skin = guard.rig_map.as_ref().map(|rm| {
                    build_skinned_matrices(
                        Some(rm),
                        &state.asset.rig_pose_deg,
                        &state.asset.turntable_deg,
                    )
                });
                let pending_mesh = guard.pending_mesh.take();
                let pending_slot_ops = std::mem::take(&mut guard.pending_slot_ops);
                let pending_hdri = guard.pending_hdri.take();
                let pending_gobo = guard.pending_gobo.take();
                let pending_matcap = guard.pending_matcap.take();
                let pending_ref_photo = guard.pending_ref_photo.take();
                let active_transform_axis = guard.active_transform_axis;
                let gizmo_pair: Option<(GizmoUniforms, GizmoUniforms)> =
                    if state.ui.gizmos_visible && state.material.preset != MaterialPreset::MatCap
                    {
                        Some((
                            guard.gizmo.build_gizmo_uniforms(&state, 0),
                            guard.gizmo.build_gizmo_uniforms(&state, 1),
                        ))
                    } else {
                        None
                    };
                Some((
                    state,
                    skin,
                    pending_mesh,
                    pending_slot_ops,
                    pending_hdri,
                    pending_gobo,
                    pending_matcap,
                    pending_ref_photo,
                    active_transform_axis,
                    gizmo_pair,
                    guard.width_px,
                    guard.height_px,
                    guard.dpr,
                    guard.viewport_transparent,
                ))
            } else {
                None
            };
            (snap, render)
        };

        if let Some(mut req) = job_snapshot {
            if let Some(ref hdr) = req.pending_hdri {
                if let Err(e) = engine.set_custom_hdri(hdr.width, hdr.height, &hdr.rgba32f) {
                    complete_snapshot_ids(
                        &shared,
                        req.async_job_id,
                        req.reply,
                        Err((FcStatus::ErrIo, format!("HDR upload failed: {e}"))),
                    );
                    continue;
                }
            }
            if let Some(op) = req.pending_gobo.take() {
                let res = match op {
                    PendingTexOp::Upload(chain) => engine.set_custom_gobo_mips(&chain),
                    PendingTexOp::Clear => {
                        engine.clear_custom_gobo();
                        Ok(())
                    }
                };
                if let Err(e) = res {
                    complete_snapshot_ids(
                        &shared,
                        req.async_job_id,
                        req.reply,
                        Err((FcStatus::ErrIo, format!("Gobo upload failed: {e}"))),
                    );
                    continue;
                }
            }
            if let Some(op) = req.pending_matcap.take() {
                let res = match op {
                    PendingTexOp::Upload(chain) => engine.set_custom_matcap_mips(&chain),
                    PendingTexOp::Clear => {
                        engine.clear_custom_matcap();
                        Ok(())
                    }
                };
                if let Err(e) = res {
                    complete_snapshot_ids(
                        &shared,
                        req.async_job_id,
                        req.reply,
                        Err((FcStatus::ErrIo, format!("MatCap upload failed: {e}"))),
                    );
                    continue;
                }
            }
            if let Some(mesh) = req.pending_mesh.take() {
                if let Err(e) = engine.set_mesh_shared(mesh) {
                    complete_snapshot_ids(
                        &shared,
                        req.async_job_id,
                        req.reply,
                        Err((FcStatus::ErrIo, format!("mesh upload failed: {e}"))),
                    );
                    continue;
                }
            }
            if let Err(e) = apply_pending_slot_ops_to_engine(&mut engine, &mut req.pending_slot_ops)
            {
                complete_snapshot_ids(
                    &shared,
                    req.async_job_id,
                    req.reply,
                    Err((FcStatus::ErrIo, format!("slot mesh upload failed: {e}"))),
                );
                continue;
            }
            let _ = req.dpr;
            let async_job_id = req.async_job_id;
            let reply = req.reply.take();
            match req.kind {
                SnapshotKind::SinglePng | SnapshotKind::SinglePngWithState => {
                    let embed_state = matches!(req.kind, SnapshotKind::SinglePngWithState);
                    match engine.render_snapshot_to_rgba8(
                        &req.state,
                        req.skin_override.as_ref(),
                        req.width,
                        req.height,
                        req.transparent_bg,
                    ) {
                        Ok(frame) => {
                            let shared_enc = Arc::clone(&shared);
                            let st_clone = req.state.clone();
                            thread::spawn(move || {
                                let encoded = if embed_state {
                                    encode_rgba8_png_with_state(
                                        frame.width,
                                        frame.height,
                                        &frame.rgba8,
                                        &st_clone,
                                    )
                                } else {
                                    encode_rgba8_png(frame.width, frame.height, &frame.rgba8)
                                }
                                .map_err(|e| (FcStatus::ErrIo, format!("PNG encode failed: {e}")));
                                complete_snapshot_ids(&shared_enc, async_job_id, reply, encoded);
                            });
                        }
                        Err(e) => {
                            complete_snapshot_ids(
                                &shared,
                                async_job_id,
                                reply,
                                Err((FcStatus::ErrGpuInit, format!("snapshot render failed: {e}"))),
                            );
                        }
                    }
                }
                SnapshotKind::ContactSheetPng => {
                    match engine.render_contact_sheet_3slot_png(
                        &req.state,
                        req.skin_override.as_ref(),
                        req.width,
                        req.height,
                        req.transparent_bg,
                    ) {
                        Ok(png_bytes) => {
                            complete_snapshot_ids(&shared, async_job_id, reply, Ok(png_bytes));
                        }
                        Err(e) => {
                            complete_snapshot_ids(
                                &shared,
                                async_job_id,
                                reply,
                                Err((FcStatus::ErrGpuInit, format!("contact sheet failed: {e}"))),
                            );
                        }
                    }
                }
                SnapshotKind::ContactSheetRgba => {
                    match engine.render_contact_sheet_3slot_rgba8(
                        &req.state,
                        req.skin_override.as_ref(),
                        req.width,
                        req.height,
                        req.transparent_bg,
                    ) {
                        Ok(frame) => {
                            complete_snapshot_ids(&shared, async_job_id, reply, Ok(frame.rgba8));
                        }
                        Err(e) => {
                            complete_snapshot_ids(
                                &shared,
                                async_job_id,
                                reply,
                                Err((FcStatus::ErrGpuInit, format!("contact sheet failed: {e}"))),
                            );
                        }
                    }
                }
            }
            continue;
        }

        if let Some((
            state,
            skin,
            pending_mesh,
            mut pending_slot_ops,
            pending_hdri,
            pending_gobo,
            pending_matcap,
            pending_ref_photo,
            active_transform_axis,
            gizmo_pair,
            width,
            height,
            dpr,
            viewport_transparent,
        )) = render_job
        {
            if let Some(ref hdr) = pending_hdri {
                if let Err(e) = engine.set_custom_hdri(hdr.width, hdr.height, &hdr.rgba32f) {
                    set_last_error(&shared, format!("HDR upload failed: {e}"));
                    continue;
                }
            }
            if let Some(op) = pending_gobo {
                let res = match op {
                    PendingTexOp::Upload(chain) => engine.set_custom_gobo_mips(&chain),
                    PendingTexOp::Clear => {
                        engine.clear_custom_gobo();
                        Ok(())
                    }
                };
                if let Err(e) = res {
                    set_last_error(&shared, format!("Gobo upload failed: {e}"));
                    continue;
                }
            }
            if let Some(op) = pending_matcap {
                let res = match op {
                    PendingTexOp::Upload(chain) => engine.set_custom_matcap_mips(&chain),
                    PendingTexOp::Clear => {
                        engine.clear_custom_matcap();
                        Ok(())
                    }
                };
                if let Err(e) = res {
                    set_last_error(&shared, format!("MatCap upload failed: {e}"));
                    continue;
                }
            }
            if let Some(op) = pending_ref_photo {
                let res = match op {
                    PendingRefPhotoOp::Upload {
                        width: rw,
                        height: rh,
                        rgba8,
                    } => engine.load_ref_photo_rgba8(rw, rh, &rgba8).map(|_| ()),
                    PendingRefPhotoOp::Clear => {
                        engine.clear_ref_photo();
                        Ok(())
                    }
                };
                if let Err(e) = res {
                    set_last_error(&shared, format!("Ref photo upload failed: {e}"));
                    continue;
                }
            }
            if let Some(mesh) = pending_mesh {
                if let Err(e) = engine.set_mesh_shared(mesh) {
                    set_last_error(&shared, format!("mesh upload failed: {e}"));
                    continue;
                }
            }
            if let Err(e) = apply_pending_slot_ops_to_engine(&mut engine, &mut pending_slot_ops) {
                set_last_error(&shared, format!("slot mesh upload failed: {e}"));
                continue;
            }
            engine.set_active_transform_axis(active_transform_axis);
            let gizmos_ref = gizmo_pair.as_ref().map(|(f, b)| (f, b));
            match engine.render_full_to_rgba8_into(
                &state,
                skin.as_ref(),
                gizmos_ref,
                width,
                height,
                dpr,
                viewport_transparent,
                false,
                0,
                &mut back_buf,
            ) {
                Ok((w, h, tier_level)) => {
                    seq = seq.saturating_add(1);
                    if let Ok(mut mb) = shared.mailbox.lock() {
                        mb.frame_seq = seq;
                        mb.width_px = w;
                        mb.height_px = h;
                        mb.tier_level = tier_level;
                        std::mem::swap(&mut mb.rgba8, &mut back_buf);
                        mb.has_new_frame = true;
                    }
                }
                Err(e) => {
                    set_last_error(&shared, format!("render failed: {e}"));
                }
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn fc_version_abi() -> u32 {
    catch_unwind(|| FC_ABI_VERSION).unwrap_or(0)
}

/// Copies the latest per-context error message into `out_buf`.
///
/// # Safety
/// `ctx` must be null or a live `FcContext` pointer; `out_buf` must be null or writable for `buf_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn fc_last_error_message(
    ctx: *const FcContext,
    out_buf: *mut c_char,
    buf_len: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        if ctx.is_null() {
            return 0;
        }
        // SAFETY: `ctx` checked non-null.
        let ctx_ref = unsafe { &*ctx };
        let msg = ctx_ref
            .shared
            .last_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if out_buf.is_null() || buf_len == 0 {
            return msg.len();
        }
        let max_bytes = buf_len - 1;
        let copy_len = if msg.len() <= max_bytes {
            msg.len()
        } else {
            let mut boundary = 0;
            for (idx, ch) in msg.char_indices() {
                let end = idx + ch.len_utf8();
                if end <= max_bytes {
                    boundary = end;
                } else {
                    break;
                }
            }
            boundary
        };
        // SAFETY: `out_buf` has capacity >= `buf_len` >= `copy_len + 1`.
        unsafe {
            std::ptr::copy_nonoverlapping(msg.as_ptr(), out_buf.cast::<u8>(), copy_len);
            *out_buf.add(copy_len) = 0;
        }
        msg.len()
    }))
    .unwrap_or(0)
}

/// Creates an offscreen `FcContext` with a dedicated event-driven GPU render thread.
///
/// # Safety
/// `data_dir_utf8` must be null or a valid NUL-terminated C string; `out_ctx` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_create_offscreen(
    width_px: u32,
    height_px: u32,
    dpr: f32,
    data_dir_utf8: *const c_char,
    out_ctx: *mut *mut FcContext,
) -> FcStatus {
    match catch_unwind(AssertUnwindSafe(|| -> Result<*mut FcContext, (FcStatus, String)> {
        if out_ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "out_ctx is null".into()));
        }
        if width_px == 0 || height_px == 0 || !dpr.is_finite() || dpr <= 0.0 {
            return Err((FcStatus::ErrInvalidArg, "invalid width/height/dpr".into()));
        }
        let data_dir = if data_dir_utf8.is_null() {
            default_heliodon_data_dir()
        } else {
            // SAFETY: Caller passed a C string pointer when non-null.
            let s = unsafe { read_c_str(data_dir_utf8)? };
            if s.trim().is_empty() {
                default_heliodon_data_dir()
            } else {
                PathBuf::from(s)
            }
        };

        let manifest = AssetManifest::from_embedded()
            .map_err(|e| (FcStatus::ErrIo, format!("manifest load failed: {e}")))?;
        let user_assets_dir = data_dir.join(&manifest.user_assets_dir_rel);

        let engine = FormCoreEngine::new_headless(HeadlessConfig {
            profile: SurfaceTargetProfile::DesktopOrKrita,
            ..Default::default()
        })
        .map_err(|e| (FcStatus::ErrGpuInit, e.to_string()))?;

        let max_texture_dim = engine.max_texture_dimension_2d();
        if width_px > max_texture_dim || height_px > max_texture_dim {
            return Err((
                FcStatus::ErrInvalidArg,
                format!("dimensions {width_px}x{height_px} exceed max texture limit {max_texture_dim}"),
            ));
        }

        let mut initial_state = HeliodonState::default();
        initial_state.sync_meta.source_app = SourceApp::KritaDocker;

        let default_mesh_arc = Arc::new(
            generate_procedural("proc_sphere")
                .ok_or_else(|| (FcStatus::ErrAssetNotFound, "proc_sphere missing".into()))?,
        );
        let shared = Arc::new(RenderShared {
            state: Mutex::new(SharedState {
                controller: StateController::new(initial_state),
                preset_store: PresetStore::new(&data_dir),
                hand_pose_store: HandPoseStore::new(&data_dir),
                session_sync: SessionSync::new(&data_dir, SourceApp::KritaDocker),
                manifest,
                user_assets_dir,
                loaded_user_assets: Vec::new(),
                rig_map: None,
                cached_mesh: Arc::clone(&default_mesh_arc),
                slot_meshes: [Some(default_mesh_arc), None, None, None],
                slot_hand_rigs: [None, None, None, None],
                pending_mesh: None,
                pending_slot_ops: [None, None, None, None],
                pending_hdri: None,
                pending_gobo: None,
                pending_matcap: None,
                pending_ref_photo: None,
                ref_photo_preview: None,
                gizmo: GizmoController::default(),
                active_transform_axis: None,
                prev_sample_state: None,
                width_px,
                height_px,
                max_texture_dim,
                dpr,
                viewport_transparent: false,
                render_requested: true,
                snapshot_queue: Vec::new(),
                worker_alive: true,
                shutdown: false,
            }),
            wake: Condvar::new(),
            mailbox: Mutex::new(FrameMailbox::default()),
            last_error: Mutex::new(String::new()),
            async_snapshots: Mutex::new(HashMap::new()),
            next_snap_id: AtomicU64::new(1),
        });

        let thread_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("heliodon-render".into())
            .spawn(move || render_worker_loop(engine, thread_shared))
            .map_err(|e| (FcStatus::ErrGpuInit, format!("spawn render thread failed: {e}")))?;

        let ctx_box = Box::new(FcContext {
            shared,
            worker: Some(worker),
        });
        Ok(Box::into_raw(ctx_box))
    })) {
        Ok(Ok(ptr)) => {
            // SAFETY: `out_ctx` verified non-null above.
            unsafe { *out_ctx = ptr };
            FcStatus::Ok
        }
        Ok(Err((code, _))) => code,
        Err(_) => FcStatus::ErrPanicCaught,
    }
}

/// Shuts down the render thread and frees `ctx`.
///
/// # Safety
/// `ctx` must be null or an owned `FcContext` pointer created by `fc_create_offscreen`, never used again after return.
#[no_mangle]
pub unsafe extern "C" fn fc_destroy(ctx: *mut FcContext) -> FcStatus {
    match catch_unwind(AssertUnwindSafe(|| {
        if ctx.is_null() {
            return FcStatus::ErrNullPtr;
        }
        // SAFETY: `ctx` was allocated via `Box::into_raw` in `fc_create_offscreen`.
        let mut ctx_box = unsafe { Box::from_raw(ctx) };
        if let Ok(mut guard) = ctx_box.shared.state.lock() {
            guard.shutdown = true;
        }
        ctx_box.shared.wake.notify_all();
        if let Some(handle) = ctx_box.worker.take() {
            let _ = handle.join();
        }
        FcStatus::Ok
    })) {
        Ok(status) => status,
        Err(_) => FcStatus::ErrPanicCaught,
    }
}

/// Resizes offscreen render targets and schedules a redraw.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer from `fc_create_offscreen`.
#[no_mangle]
pub unsafe extern "C" fn fc_resize(
    ctx: *mut FcContext,
    width_px: u32,
    height_px: u32,
    dpr: f32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if width_px == 0 || height_px == 0 || !dpr.is_finite() || dpr <= 0.0 {
            return Err((FcStatus::ErrInvalidArg, "invalid resize dimensions".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        if width_px > guard.max_texture_dim || height_px > guard.max_texture_dim {
            return Err((
                FcStatus::ErrInvalidArg,
                format!(
                    "dimensions {width_px}x{height_px} exceed max texture limit {}",
                    guard.max_texture_dim
                ),
            ));
        }
        guard.width_px = width_px;
        guard.height_px = height_px;
        guard.dpr = dpr;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Marks the scene dirty and wakes the render thread.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer from `fc_create_offscreen`.
#[no_mangle]
pub unsafe extern "C" fn fc_request_render(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Toggles transparent backdrop rendering on the live offscreen viewport (for Krita Canvas Overlay).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer from `fc_create_offscreen`.
#[no_mangle]
pub unsafe extern "C" fn fc_set_viewport_transparent(
    ctx: *mut FcContext,
    transparent: bool,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        if guard.viewport_transparent != transparent {
            guard.viewport_transparent = transparent;
            guard.render_requested = true;
            ctx_ref.shared.wake.notify_one();
        }
        Ok(())
    })
}

/// Polls the double-buffered RGBA8 mailbox without blocking on GPU work.
///
/// # Safety
/// `ctx`, `out_info`, and (when a frame is ready) `out_rgba` for `out_capacity` bytes must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_poll_frame_rgba8(
    ctx: *mut FcContext,
    out_rgba: *mut u8,
    out_capacity: usize,
    out_info: *mut FcFrameInfo,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_info.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_poll_frame_rgba8".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut mb = ctx_ref
            .shared
            .mailbox
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "mailbox lock poisoned".into()))?;

        let info = FcFrameInfo {
            frame_seq: mb.frame_seq,
            width_px: mb.width_px,
            height_px: mb.height_px,
            stride_bytes: mb.width_px.saturating_mul(4),
            tier_level: mb.tier_level,
            has_new_frame: mb.has_new_frame,
        };
        // SAFETY: `out_info` verified non-null.
        unsafe { *out_info = info };

        if !mb.has_new_frame {
            return Ok(());
        }
        if out_rgba.is_null() {
            return Err((FcStatus::ErrNullPtr, "out_rgba is null".into()));
        }
        let needed = mb.rgba8.len();
        if out_capacity < needed {
            return Err((
                FcStatus::ErrBufferTooSmall,
                format!("out_capacity {out_capacity} < needed {needed}"),
            ));
        }
        // SAFETY: `out_rgba` is valid for `out_capacity >= needed` bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(mb.rgba8.as_ptr(), out_rgba, needed);
        }
        mb.has_new_frame = false;
        Ok(())
    })
}

/// Renders an on-demand PNG snapshot (optionally transparent) into a buffer freed by `fc_free_bytes`.
///
/// # Safety
/// `ctx`, `out_png_bytes`, and `out_len` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_render_snapshot_png(
    ctx: *mut FcContext,
    width_px: u32,
    height_px: u32,
    transparent_bg: bool,
    out_png_bytes: *mut *mut u8,
    out_len: *mut usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_png_bytes.is_null() || out_len.is_null() {
            return Err((FcStatus::ErrNullPtr, "null output pointer".into()));
        }
        if width_px == 0 || height_px == 0 {
            return Err((FcStatus::ErrInvalidArg, "snapshot width/height must be > 0".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let (tx, rx) = mpsc::channel();
        {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            if !guard.worker_alive {
                return Err((FcStatus::ErrGpuInit, "render thread is not running".into()));
            }
            if width_px > guard.max_texture_dim || height_px > guard.max_texture_dim {
                return Err((
                    FcStatus::ErrInvalidArg,
                    format!(
                        "snapshot {width_px}x{height_px} exceeds max texture limit {}",
                        guard.max_texture_dim
                    ),
                ));
            }
            let state = guard.controller.state().clone();
            let skin_override = guard.rig_map.as_ref().map(|rm| {
                build_skinned_matrices(
                    Some(rm),
                    &state.asset.rig_pose_deg,
                    &state.asset.turntable_deg,
                )
            });
            let pending_mesh = guard.pending_mesh.take();
            let pending_slot_ops = std::mem::take(&mut guard.pending_slot_ops);
            let pending_hdri = guard.pending_hdri.take();
            let pending_gobo = guard.pending_gobo.take();
            let pending_matcap = guard.pending_matcap.take();
            let dpr = guard.dpr;
            guard.snapshot_queue.push(SnapshotRequest {
                kind: SnapshotKind::SinglePng,
                state,
                width: width_px,
                height: height_px,
                dpr,
                transparent_bg,
                skin_override,
                pending_mesh,
                pending_slot_ops,
                pending_hdri,
                pending_gobo,
                pending_matcap,
                async_job_id: None,
                reply: Some(tx),
            });
            ctx_ref.shared.wake.notify_one();
        }

        let png_bytes = rx
            .recv_timeout(Duration::from_secs(15))
            .map_err(|e| (FcStatus::ErrGpuInit, format!("render thread snapshot timeout/closed: {e}")))??;
        let len = png_bytes.len();
        let boxed: Box<[u8]> = png_bytes.into_boxed_slice();
        let raw_ptr = Box::into_raw(boxed).cast::<u8>();
        // SAFETY: `out_png_bytes` and `out_len` verified non-null.
        unsafe {
            *out_png_bytes = raw_ptr;
            *out_len = len;
        }
        Ok(())
    })
}

/// Frees a byte slice returned by `fc_render_snapshot_png`.
///
/// # Safety
/// `(ptr, len)` must be null/0 or the exact pointer and length previously returned by `fc_render_snapshot_png`.
#[no_mangle]
pub unsafe extern "C" fn fc_free_bytes(ptr: *mut u8, len: usize) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if ptr.is_null() || len == 0 {
            return;
        }
        // SAFETY: `ptr` + `len` came from `Box::into_raw(Vec::into_boxed_slice)` in `fc_render_snapshot_png`.
        unsafe {
            let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr, len);
            drop(Box::from_raw(slice_ptr));
        }
    }));
}

/// Orbits the camera by `(delta_yaw_rad, delta_pitch_rad)` and marks dirty.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_camera_orbit(
    ctx: *mut FcContext,
    delta_yaw_rad: f32,
    delta_pitch_rad: f32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if !delta_yaw_rad.is_finite() || !delta_pitch_rad.is_finite() {
            return Err((FcStatus::ErrInvalidArg, "non-finite orbit delta".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.controller.orbit_camera(delta_yaw_rad, delta_pitch_rad);
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Zooms the camera by `delta_zoom` and marks dirty.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_camera_zoom(ctx: *mut FcContext, delta_zoom: f32) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if !delta_zoom.is_finite() {
            return Err((FcStatus::ErrInvalidArg, "non-finite zoom delta".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.controller.zoom_camera(delta_zoom);
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Pans the camera target in screen space and marks dirty.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_camera_pan(ctx: *mut FcContext, delta_x: f32, delta_y: f32) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if !delta_x.is_finite() || !delta_y.is_finite() {
            return Err((FcStatus::ErrInvalidArg, "non-finite pan delta".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.controller.pan_camera(delta_x, delta_y);
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Resets the camera to default framing and marks dirty.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_camera_reset(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.controller.reset_camera();
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Updates spherical direction and intensity for light `light_idx` (`0..4`).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_set_light_spherical(
    ctx: *mut FcContext,
    light_idx: u32,
    azimuth_deg: f32,
    elevation_deg: f32,
    intensity: f32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if light_idx >= 4
            || !azimuth_deg.is_finite()
            || !elevation_deg.is_finite()
            || !intensity.is_finite()
        {
            return Err((FcStatus::ErrInvalidArg, "invalid light spherical args".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let lights = &mut guard.controller.state_mut().lighting.lights;
        let idx = light_idx as usize;
        while lights.len() <= idx {
            let next_i = lights.len();
            let kind = match next_i {
                1 => LightKind::Fill,
                2 => LightKind::Rim,
                _ => LightKind::Area,
            };
            lights.push(LightEntry {
                id: format!("light_{}", next_i + 1),
                kind,
                azimuth_deg: 0.0,
                elevation_deg: 20.0,
                distance: 2.5,
                intensity: 0.8,
                kelvin: 5600,
                color_mode: LightColorMode::Kelvin,
                tint_rgb: [1.0, 1.0, 1.0],
                area_size: [1.0, 1.0],
                enabled: true,
                muted: false,
                solo: false,
                casts_shadow: false,
            });
        }
        let l = &mut lights[idx];
        l.azimuth_deg = azimuth_deg.clamp(-180.0, 180.0);
        l.elevation_deg = elevation_deg.clamp(-90.0, 90.0);
        l.intensity = intensity.clamp(0.0, 20.0);
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Sets a float32 parameter by `FcParamId` and marks dirty.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_set_param_f32(ctx: *mut FcContext, param_id: u32, value: f32) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if !value.is_finite() {
            return Err((FcStatus::ErrInvalidArg, "non-finite f32 param".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let selected_idx = guard.gizmo.selected_idx;
        let len = guard.controller.state().lighting.lights.len();
        match param_id {
            1 => guard.controller.state_mut().lighting.lights[0].azimuth_deg = value.clamp(-180.0, 180.0),
            2 => guard.controller.state_mut().lighting.lights[0].elevation_deg = value.clamp(-90.0, 90.0),
            3 => guard.controller.state_mut().lighting.lights[0].intensity = value.clamp(0.0, 20.0),
            4 => {
                let idx = selected_idx.min(len.saturating_sub(1));
                guard
                    .controller
                    .set_light_kelvin(idx, value.round().clamp(1800.0, 12000.0) as u32);
            }
            5 => guard.controller.state_mut().lighting.exposure_ev = value.clamp(-6.0, 6.0),
            6 => guard.controller.state_mut().lighting.hdri.rotation_deg = value.rem_euclid(360.0),
            7 => guard.controller.state_mut().lighting.hdri.intensity = value.clamp(0.0, 5.0),
            8 => guard.controller.state_mut().value_study.notan_threshold_bias = value.clamp(-0.5, 0.5),
            9 => guard.controller.state_mut().value_study.squint_amount = value.clamp(0.0, 1.0),
            10 => {
                let lens = value.round() as u32;
                if !matches!(lens, 24 | 35 | 50 | 85 | 135) {
                    return Err((FcStatus::ErrInvalidArg, format!("unsupported lens {lens}mm")));
                }
                guard.controller.state_mut().camera.focal_length_mm = lens;
            }
            11 => guard.controller.state_mut().asset.turntable_deg.yaw = value.clamp(-180.0, 180.0),
            12 => guard.controller.state_mut().asset.turntable_deg.pitch = value.clamp(-90.0, 90.0),
            13 => guard.controller.state_mut().asset.turntable_deg.roll = value.clamp(-180.0, 180.0),
            14 => guard.controller.state_mut().material.roughness = value.clamp(0.04, 1.0),
            15 => guard.controller.state_mut().material.sss_weight = value.clamp(0.0, 1.0),
            16 => guard.controller.state_mut().material.fresnel_rim_weight = value.clamp(0.0, 1.0),
            17 => guard.controller.state_mut().lighting.hemisphere.intensity = value.clamp(0.0, 3.0),
            18 => guard.controller.state_mut().lighting.shadow_blocker.azimuth_deg = value.clamp(-180.0, 180.0),
            19 => guard.controller.state_mut().lighting.shadow_blocker.elevation_deg = value.clamp(-90.0, 90.0),
            20 => guard.controller.state_mut().lighting.shadow_blocker.size = value.clamp(0.1, 3.0),
            21 => {
                let soft = value.clamp(0.0, 1.0);
                let side = 0.15 + soft * 1.85;
                let idx = selected_idx.min(len.saturating_sub(1));
                if let Some(light) = guard.controller.state_mut().lighting.lights.get_mut(idx) {
                    light.area_size = [side, side];
                }
            }
            22 => guard.controller.state_mut().lighting.gobo_scale = value.clamp(0.25, 4.0),
            23 => guard.controller.state_mut().lighting.gobo_rotation_deg = value.clamp(-360.0, 360.0),
            24 => guard.controller.state_mut().lighting.gobo_softness = value.clamp(0.0, 1.0),
            25 => guard.controller.state_mut().material.toon_hardness = value.clamp(0.0, 1.0),
            26 => guard.controller.state_mut().material.hair_anisotropy = value.clamp(0.0, 1.0),
            27 => guard.controller.state_mut().material.cloth_sheen = value.clamp(0.0, 1.0),
            28 => guard.controller.state_mut().material.ceramic_clearcoat = value.clamp(0.0, 1.0),
            29 => guard.controller.state_mut().guides.loomis_offset_y = value.clamp(-0.5, 0.5),
            30 => guard.controller.state_mut().guides.loomis_scale = value.clamp(0.5, 1.6),
            31 => guard.controller.state_mut().guides.grid_opacity = value.clamp(0.0, 1.0),
            32 => guard.controller.state_mut().reference.opacity = value.clamp(0.0, 1.0),
            33 => guard.controller.state_mut().reference.split_pos = value.clamp(0.20, 0.80),
            34 => guard.controller.state_mut().reference.pan_xy[0] = value.clamp(-2.0, 2.0),
            35 => guard.controller.state_mut().reference.pan_xy[1] = value.clamp(-2.0, 2.0),
            36 => guard.controller.state_mut().reference.zoom = value.clamp(0.25, 4.0),
            _ => return Err((FcStatus::ErrInvalidArg, format!("unknown f32 param {param_id}"))),
        }
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Sets a uint32/enum/bool parameter by `FcParamId` and marks dirty.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_set_param_u32(ctx: *mut FcContext, param_id: u32, value: u32) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let g = &mut *guard;
        match param_id {
            100 => {
                g.controller.state_mut().value_study.value_mode = ValueMode::from_u32(value)
                    .ok_or_else(|| (FcStatus::ErrInvalidArg, "invalid value mode".into()))?;
            }
            101 => {
                g.controller.state_mut().material.preset = MaterialPreset::from_u32(value)
                    .ok_or_else(|| (FcStatus::ErrInvalidArg, "invalid material preset".into()))?;
            }
            102 => {
                g.controller.state_mut().lighting.hdri.source = HdriSource::from_index(value)
                    .ok_or_else(|| (FcStatus::ErrInvalidArg, "invalid HDRI index".into()))?;
            }
            103 => {
                g.controller.state_mut().camera.projection = match value {
                    0 => ProjectionMode::Perspective,
                    1 => ProjectionMode::Ortho,
                    _ => return Err((FcStatus::ErrInvalidArg, "invalid projection mode".into())),
                };
            }
            104 => {
                g.controller.state_mut().value_study.tonemap = TonemapMode::from_u32(value)
                    .ok_or_else(|| (FcStatus::ErrInvalidArg, "invalid tonemap mode".into()))?;
            }
            105 => g.controller.state_mut().value_study.terminator_enabled = value != 0,
            106 => g.controller.state_mut().value_study.squint_enabled = value != 0,
            107 => g.controller.state_mut().ui.calibrated_gray_backdrop = value != 0,
            108 => g.controller.state_mut().ui.calibrated_gray_frame = value != 0,
            109 => g.controller.state_mut().camera.flip_h = value != 0,
            110 => g.controller.state_mut().camera.locked = value != 0,
            111 => g.controller.state_mut().material.planar_shading = value != 0,
            112 => g.controller.state_mut().asset.ground_plane_enabled = value != 0,
            113 => g.controller.state_mut().lighting.shadow_blocker.enabled = value != 0,
            114 => {
                g.controller.state_mut().ui.gizmos_visible = value != 0;
                let snapshot = g.controller.state().clone();
                g.gizmo.sync_immediate(&snapshot);
            }
            115 => {
                g.controller.state_mut().ui.gizmos_auto_hide = value != 0;
                let snapshot = g.controller.state().clone();
                g.gizmo.sync_immediate(&snapshot);
            }
            116 => g.controller.state_mut().lighting.hemisphere.enabled = value != 0,
            117 => {
                g.controller.state_mut().lighting.gobo_mode = GoboMode::from_u32(value)
                    .ok_or_else(|| (FcStatus::ErrInvalidArg, "invalid gobo mode".into()))?;
            }
            118 => g.controller.set_warm_key_cool_bounce_lock(value != 0),
            119 => g.controller.state_mut().value_study.form_vs_cast_shadow_mode = value != 0,
            120 => {
                if !(2..=6).contains(&value) {
                    return Err((FcStatus::ErrInvalidArg, "toon_steps must be 2..=6".into()));
                }
                g.controller.state_mut().material.toon_steps = value;
            }
            121 => {
                if value > 4 {
                    return Err((FcStatus::ErrInvalidArg, "matcap_preset must be 0..=4".into()));
                }
                g.controller.state_mut().material.matcap_preset_id = value;
            }
            122 => g.controller.state_mut().guides.loomis_guides_enabled = value != 0,
            123 => {
                g.controller.state_mut().guides.perspective_grid_mode =
                    PerspectiveGridMode::from_u32(value)
                        .ok_or_else(|| (FcStatus::ErrInvalidArg, "invalid perspective grid mode".into()))?;
            }
            124 => {
                g.controller.state_mut().reference.view_mode = RefViewMode::from_u32(value)
                    .ok_or_else(|| (FcStatus::ErrInvalidArg, "invalid ref view mode".into()))?;
            }
            125 => g.controller.state_mut().reference.filter_enabled = value != 0,
            126 => g.controller.state_mut().reference.lock_pan_zoom = value != 0,
            127 => g.controller.state_mut().reference.light_is_rim = value != 0,
            _ => return Err((FcStatus::ErrInvalidArg, format!("unknown u32 param {param_id}"))),
        }
        g.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Sets Euler angles (degrees) for a `FcRigRegion` bone and marks dirty.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_set_rig_bone_euler(
    ctx: *mut FcContext,
    region: u32,
    yaw_deg: f32,
    pitch_deg: f32,
    roll_deg: f32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if !yaw_deg.is_finite() || !pitch_deg.is_finite() || !roll_deg.is_finite() {
            return Err((FcStatus::ErrInvalidArg, "non-finite bone euler".into()));
        }
        let region_enum = RigRegion::from_u32(region)
            .ok_or_else(|| (FcStatus::ErrInvalidArg, format!("unknown rig region {region}")))?;
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let pose = &mut guard.controller.state_mut().asset.rig_pose_deg;
        let slot = match region_enum {
            RigRegion::Head => &mut pose.head,
            RigRegion::Neck => &mut pose.neck,
            RigRegion::EyeL => &mut pose.eye_l,
            RigRegion::EyeR => &mut pose.eye_r,
            RigRegion::ShoulderL => &mut pose.shoulder_l,
            RigRegion::ShoulderR => &mut pose.shoulder_r,
        };
        slot.yaw = yaw_deg.clamp(-180.0, 180.0);
        slot.pitch = pitch_deg.clamp(-180.0, 180.0);
        slot.roll = roll_deg.clamp(-180.0, 180.0);
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Applies a UTF-8 JSON `HeliodonState` snapshot (`contracts/state_schema.json`).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer; `json_utf8` must be readable for `json_len` bytes (or NUL-terminated when `json_len == 0`).
#[no_mangle]
pub unsafe extern "C" fn fc_apply_state_json(
    ctx: *mut FcContext,
    json_utf8: *const c_char,
    json_len: usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || json_utf8.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_apply_state_json".into()));
        }
        let s = if json_len == 0 {
            // SAFETY: Caller passed a NUL-terminated string when `json_len == 0`.
            unsafe { read_c_str(json_utf8)? }
        } else {
            if json_len > isize::MAX as usize {
                return Err((FcStatus::ErrInvalidArg, "json_len exceeds isize::MAX".into()));
            }
            // SAFETY: `json_utf8` has at least `json_len` readable bytes (`<= isize::MAX`).
            let slice = unsafe { std::slice::from_raw_parts(json_utf8.cast::<u8>(), json_len) };
            std::str::from_utf8(slice)
                .map_err(|_| (FcStatus::ErrInvalidUtf8, "invalid UTF-8 JSON".into()))?
        };
        let parsed_state = HeliodonState::from_json_str(s)
            .map_err(|e| (FcStatus::ErrJsonParse, e.to_string()))?;

        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let (prev_asset_id, manifest, user_assets_dir) = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            (
                guard.controller.state().asset.asset_id.clone(),
                guard.manifest.clone(),
                guard.user_assets_dir.clone(),
            )
        };
        let mut next_state = parsed_state;
        let resolved_slots = next_state.resolved_scene_slots();
        let mut loaded_slots: [Option<LoadedAssetArcs>; MAX_SCENE_SLOTS] =
            [None, None, None, None];
        for (i, slot) in resolved_slots.iter().enumerate() {
            if slot.enabled && !slot.asset_id.is_empty() {
                let already_loaded = {
                    let guard = ctx_ref
                        .shared
                        .state
                        .lock()
                        .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
                    guard.slot_meshes[i]
                        .as_ref()
                        .is_some_and(|m| m.asset_id == slot.asset_id)
                };
                if !already_loaded {
                    loaded_slots[i] = Some(load_asset_shared_fast(
                        &manifest,
                        &slot.asset_id,
                        &user_assets_dir,
                    )?);
                }
            }
        }
        let loaded_if_changed = if next_state.asset.asset_id != prev_asset_id && loaded_slots[0].is_none() {
            Some(load_asset_shared_fast(&manifest, &next_state.asset.asset_id, &user_assets_dir)?)
        } else {
            None
        };

        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        for (i, loaded_opt) in loaded_slots.into_iter().enumerate() {
            if let Some((mesh_arc, rig_map, hand_rig)) = loaded_opt {
                if i == 0 {
                    next_state.asset.asset_id = mesh_arc.asset_id.clone();
                    guard.rig_map = rig_map;
                    guard.cached_mesh = Arc::clone(&mesh_arc);
                }
                guard.slot_meshes[i] = Some(Arc::clone(&mesh_arc));
                guard.slot_hand_rigs[i] = hand_rig.clone();
                guard.pending_slot_ops[i] = Some(PendingSlotOp::SetMesh {
                    mesh: mesh_arc,
                    hand_rig,
                });
            } else if !resolved_slots[i].enabled {
                guard.slot_meshes[i] = None;
                guard.slot_hand_rigs[i] = None;
                guard.pending_slot_ops[i] = Some(PendingSlotOp::Clear);
            }
        }
        if let Some((mesh_arc, rig_map, hand_rig)) = loaded_if_changed {
            next_state.asset.asset_id = mesh_arc.asset_id.clone();
            guard.rig_map = rig_map;
            guard.cached_mesh = Arc::clone(&mesh_arc);
            guard.slot_meshes[0] = Some(Arc::clone(&mesh_arc));
            guard.slot_hand_rigs[0] = hand_rig.clone();
            guard.pending_slot_ops[0] = Some(PendingSlotOp::SetMesh {
                mesh: mesh_arc,
                hand_rig,
            });
        }
        *guard.controller.state_mut() = next_state;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Serializes the active `HeliodonState` as UTF-8 JSON into `out_buf`.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer; `out_buf` must be writable for `buf_len` bytes and `out_written` valid or null.
#[no_mangle]
pub unsafe extern "C" fn fc_export_state_json(
    ctx: *const FcContext,
    out_buf: *mut c_char,
    buf_len: usize,
    out_written: *mut usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let json = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            guard
                .controller
                .export_json()
                .map_err(|e| (FcStatus::ErrJsonParse, e.to_string()))?
        };
        // SAFETY: `out_buf` and `out_written` validated inside `write_utf8_buf`.
        unsafe { write_utf8_buf(&json, out_buf, buf_len, out_written) }
    })
}

/// Loads a procedural or user-supplied logical `asset_id` (falling back safely if absent).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer; `asset_id_utf8` must be a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn fc_load_asset_by_id(
    ctx: *mut FcContext,
    asset_id_utf8: *const c_char,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `asset_id_utf8` validated non-null and NUL-terminated.
        let asset_id = unsafe { read_c_str(asset_id_utf8)? };
        if !is_valid_logical_asset_id(asset_id) {
            return Err((
                FcStatus::ErrInvalidArg,
                "asset_id must match [A-Za-z0-9_-]{1,128}".into(),
            ));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let (manifest, user_assets_dir) = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            (guard.manifest.clone(), guard.user_assets_dir.clone())
        };
        let (mesh_arc, rig_map, hand_rig) =
            load_asset_shared_fast(&manifest, asset_id, &user_assets_dir)?;
        let resolved_id = mesh_arc.asset_id.clone();

        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.rig_map = rig_map;
        guard.cached_mesh = Arc::clone(&mesh_arc);
        guard.slot_meshes[0] = Some(Arc::clone(&mesh_arc));
        guard.slot_hand_rigs[0] = hand_rig.clone();
        guard.pending_slot_ops[0] = Some(PendingSlotOp::SetMesh {
            mesh: mesh_arc,
            hand_rig,
        });
        guard.controller.state_mut().asset.asset_id = resolved_id.clone();
        if !guard.controller.state().scene_slots.is_empty() {
            let slots = guard.controller.state_mut().ensure_scene_slots();
            slots[0].enabled = true;
            slots[0].asset_id = resolved_id;
        }
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Imports a `.glb`/`.gltf`/`.obj`/`.fbx`/`.hdr` asset from `path_utf8`.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer; `path_utf8` must be a NUL-terminated C string and `out_asset_id_buf` null or writable for `out_cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn fc_import_asset_file(
    ctx: *mut FcContext,
    path_utf8: *const c_char,
    out_asset_id_buf: *mut c_char,
    out_cap: usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `path_utf8` validated non-null and NUL-terminated.
        let path_str = unsafe { read_c_str(path_utf8)? };
        let path = PathBuf::from(path_str);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        if ext == "hdr" {
            if !out_asset_id_buf.is_null() && out_cap < "custom_hdr".len() + 1 {
                return Err((FcStatus::ErrBufferTooSmall, "out_asset_id_buf too small".into()));
            }
            let bytes = std::fs::read(&path)
                .map_err(|e| (FcStatus::ErrIo, format!("read HDR failed: {e}")))?;
            let hdr = load_radiance_hdr(&bytes)
                .map_err(|e| (FcStatus::ErrIo, format!("parse HDR failed: {e}")))?;
            // SAFETY: `ctx` verified non-null.
            let ctx_ref = unsafe { &*ctx };
            {
                let mut guard = ctx_ref
                    .shared
                    .state
                    .lock()
                    .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
                guard.pending_hdri = Some(hdr);
                let st = guard.controller.state_mut();
                st.lighting.hdri.source = HdriSource::Custom;
                st.lighting.hdri.custom_path = Some(path_str.to_string());
                guard.render_requested = true;
                ctx_ref.shared.wake.notify_one();
            }
            if !out_asset_id_buf.is_null() {
                // SAFETY: `out_asset_id_buf` checked non-null and >= required cap.
                unsafe { write_utf8_buf("custom_hdr", out_asset_id_buf, out_cap, std::ptr::null_mut())? };
            }
            return Ok(());
        }

        let expected_id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(sanitize_asset_id)
            .unwrap_or_else(|| "imported_asset".to_string());
        if !out_asset_id_buf.is_null() && out_cap < expected_id.len() + 1 {
            return Err((
                FcStatus::ErrBufferTooSmall,
                format!("out_cap {out_cap} < required {}", expected_id.len() + 1),
            ));
        }

        let loaded = import_mesh_from_file(&path, Some(&expected_id), None)
            .map_err(|e| (FcStatus::ErrIo, e.to_string()))?;
        let asset_id = loaded.mesh.asset_id.clone();

        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            if !guard.loaded_user_assets.contains(&asset_id) {
                guard.loaded_user_assets.push(asset_id.clone());
            }
            let mesh_arc = Arc::new(loaded.mesh);
            let hand_rig = loaded.hand_rig.map(Arc::new);
            guard.rig_map = loaded.rig_map;
            guard.cached_mesh = Arc::clone(&mesh_arc);
            guard.slot_meshes[0] = Some(Arc::clone(&mesh_arc));
            guard.slot_hand_rigs[0] = hand_rig.clone();
            guard.pending_slot_ops[0] = Some(PendingSlotOp::SetMesh {
                mesh: mesh_arc,
                hand_rig,
            });
            guard.controller.state_mut().asset.asset_id = asset_id.clone();
            if !guard.controller.state().scene_slots.is_empty() {
                let slots = guard.controller.state_mut().ensure_scene_slots();
                slots[0].enabled = true;
                slots[0].asset_id = asset_id.clone();
            }
            guard.render_requested = true;
            ctx_ref.shared.wake.notify_one();
        }

        if !out_asset_id_buf.is_null() {
            // SAFETY: `out_asset_id_buf` verified non-null.
            unsafe { write_utf8_buf(&asset_id, out_asset_id_buf, out_cap, std::ptr::null_mut())? };
        }
        Ok(())
    })
}

/// Extracts 3 OKLab swatches + estimated Kelvin from RGBA8 canvas bytes and optionally tints the rig.
///
/// # Safety
/// `ctx` and `out_sample` must be valid pointers; `rgba8` must be readable for `width * height * 4` bytes.
#[no_mangle]
pub unsafe extern "C" fn fc_sample_canvas_rgba(
    ctx: *mut FcContext,
    rgba8: *const u8,
    width: u32,
    height: u32,
    auto_apply: bool,
    out_sample: *mut FcCanvasSample,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || rgba8.is_null() || out_sample.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_sample_canvas_rgba".into()));
        }
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| (FcStatus::ErrInvalidArg, "overflow in sample dimensions".into()))?;
        if len == 0 || len > isize::MAX as usize {
            return Err((FcStatus::ErrInvalidArg, "invalid sample dimensions".into()));
        }
        // SAFETY: Caller guarantees `rgba8` points to `width * height * 4` readable bytes.
        let bytes = unsafe { std::slice::from_raw_parts(rgba8, len) };
        let res = sample_canvas_rgba8(bytes, width, height)
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;

        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            let key_rgb = [res.key_rgba[0], res.key_rgba[1], res.key_rgba[2]];
            let mid_rgb = [res.mid_rgba[0], res.mid_rgba[1], res.mid_rgba[2]];
            let shadow_rgb = [res.shadow_rgba[0], res.shadow_rgba[1], res.shadow_rgba[2]];
            guard.controller.apply_canvas_sample_hex(
                key_rgb,
                mid_rgb,
                shadow_rgb,
                res.estimated_kelvin,
                auto_apply,
            );
            let st = guard.controller.state_mut();
            st.canvas_sample.key_hex = srgb_u8_to_hex(key_rgb);
            st.canvas_sample.mid_hex = srgb_u8_to_hex(mid_rgb);
            st.canvas_sample.shadow_hex = srgb_u8_to_hex(shadow_rgb);
            if auto_apply {
                guard.render_requested = true;
                ctx_ref.shared.wake.notify_one();
            }
        }

        // SAFETY: `out_sample` verified non-null.
        unsafe {
            *out_sample = FcCanvasSample {
                key_rgba: res.key_rgba,
                mid_rgba: res.mid_rgba,
                shadow_rgba: res.shadow_rgba,
                estimated_kelvin: res.estimated_kelvin,
                applied_to_rig: auto_apply,
            };
        }
        Ok(())
    })
}

/// Lists saved presets as a UTF-8 JSON array.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer; `out_buf` must be writable for `buf_len` bytes and `out_written` valid or null.
#[no_mangle]
pub unsafe extern "C" fn fc_preset_list_json(
    ctx: *const FcContext,
    out_buf: *mut c_char,
    buf_len: usize,
    out_written: *mut usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let preset_store = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            guard.preset_store.clone()
        };
        let list = preset_store
            .list_presets()
            .map_err(|e| (FcStatus::ErrIo, e.to_string()))?;
        let json = serde_json::to_string(&list)
            .map_err(|e| (FcStatus::ErrJsonParse, e.to_string()))?;
        // SAFETY: Buffer validation occurs inside `write_utf8_buf`.
        unsafe { write_utf8_buf(&json, out_buf, buf_len, out_written) }
    })
}

/// Atomically saves the active state as a preset JSON file and writes its UUID to `out_preset_id_buf`.
///
/// # Safety
/// `ctx` must be live; `name_utf8` and `category_utf8` must be valid C strings; `out_preset_id_buf` must be null or writable for `out_cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn fc_preset_save_atomic(
    ctx: *mut FcContext,
    name_utf8: *const c_char,
    category_utf8: *const c_char,
    out_preset_id_buf: *mut c_char,
    out_cap: usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `name_utf8` and `category_utf8` validated non-null.
        let name = unsafe { read_c_str(name_utf8)? };
        let cat_str = unsafe { read_c_str(category_utf8)? };
        let category = match cat_str {
            "classic" => PresetCategory::Classic,
            "portrait" => PresetCategory::Portrait,
            "dramatic" => PresetCategory::Dramatic,
            "custom" => PresetCategory::Custom,
            _ => return Err((FcStatus::ErrInvalidArg, format!("invalid category '{cat_str}'"))),
        };
        if !out_preset_id_buf.is_null() && out_cap < 37 {
            return Err((
                FcStatus::ErrBufferTooSmall,
                format!("out_preset_id_buf capacity {out_cap} < 37 for UUID"),
            ));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let (preset_store, state_snapshot) = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            (guard.preset_store.clone(), guard.controller.state().clone())
        };
        let preset = PresetFile::from_state(
            name,
            category,
            PresetSourceApp::KritaDocker,
            &state_snapshot,
        )
        .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        let preset_id = preset.id.clone();
        preset_store
            .save_atomic(&preset)
            .map_err(|e| (FcStatus::ErrIo, e.to_string()))?;
        if !out_preset_id_buf.is_null() {
            // SAFETY: `out_preset_id_buf` verified non-null.
            unsafe {
                write_utf8_buf(&preset_id, out_preset_id_buf, out_cap, std::ptr::null_mut())?
            };
        }
        Ok(())
    })
}

/// Loads a saved preset by UUID and marks dirty.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer; `preset_id_utf8` must be a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn fc_preset_load(ctx: *mut FcContext, preset_id_utf8: *const c_char) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `preset_id_utf8` validated non-null.
        let id = unsafe { read_c_str(preset_id_utf8)? };
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let (preset_store, avail, mut next_state, prev_asset_id, manifest, user_assets_dir) = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            (
                guard.preset_store.clone(),
                guard.loaded_user_assets.clone(),
                guard.controller.state().clone(),
                guard.controller.state().asset.asset_id.clone(),
                guard.manifest.clone(),
                guard.user_assets_dir.clone(),
            )
        };
        let preset = preset_store
            .load(id)
            .map_err(|e| (FcStatus::ErrAssetNotFound, e.to_string()))?;
        apply_preset_to_state(&preset, &mut next_state, &avail)
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        let target_asset = next_state.asset.asset_id.clone();
        let loaded_if_changed = if target_asset != prev_asset_id {
            Some(load_asset_shared_fast(&manifest, &target_asset, &user_assets_dir)?)
        } else {
            None
        };

        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        if let Some((mesh_arc, rig_map, hand_rig)) = loaded_if_changed {
            next_state.asset.asset_id = mesh_arc.asset_id.clone();
            guard.rig_map = rig_map;
            guard.cached_mesh = Arc::clone(&mesh_arc);
            guard.slot_meshes[0] = Some(Arc::clone(&mesh_arc));
            guard.slot_hand_rigs[0] = hand_rig.clone();
            guard.pending_slot_ops[0] = Some(PendingSlotOp::SetMesh {
                mesh: mesh_arc,
                hand_rig,
            });
        }
        *guard.controller.state_mut() = next_state;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Deletes a saved preset by UUID.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer; `preset_id_utf8` must be a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn fc_preset_delete(ctx: *mut FcContext, preset_id_utf8: *const c_char) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `preset_id_utf8` validated non-null.
        let id = unsafe { read_c_str(preset_id_utf8)? };
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let preset_store = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            guard.preset_store.clone()
        };
        preset_store
            .delete(id)
            .map_err(|e| (FcStatus::ErrIo, e.to_string()))?;
        Ok(())
    })
}

/// Polls `session.json` and applies state if written by another app with a newer revision.
///
/// # Safety
/// `ctx` and `out_applied` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_session_sync_read(ctx: *mut FcContext, out_applied: *mut bool) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_applied.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_session_sync_read".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let (mut session_sync, prev_asset_id, manifest, user_assets_dir) = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            (
                guard.session_sync.clone(),
                guard.controller.state().asset.asset_id.clone(),
                guard.manifest.clone(),
                guard.user_assets_dir.clone(),
            )
        };
        let newer = session_sync
            .poll_if_newer()
            .map_err(|e| (FcStatus::ErrIo, e.to_string()))?;
        let loaded_if_changed = if let Some(ref new_state) = newer {
            if new_state.asset.asset_id != prev_asset_id {
                Some(load_asset_shared_fast(&manifest, &new_state.asset.asset_id, &user_assets_dir)?)
            } else {
                None
            }
        } else {
            None
        };

        let applied = {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            guard.session_sync = session_sync;
            if let Some(mut new_state) = newer {
                if let Some((mesh_arc, rig_map, hand_rig)) = loaded_if_changed {
                    new_state.asset.asset_id = mesh_arc.asset_id.clone();
                    guard.rig_map = rig_map;
                    guard.cached_mesh = Arc::clone(&mesh_arc);
                    guard.slot_meshes[0] = Some(Arc::clone(&mesh_arc));
                    guard.slot_hand_rigs[0] = hand_rig.clone();
                    guard.pending_slot_ops[0] = Some(PendingSlotOp::SetMesh {
                        mesh: mesh_arc,
                        hand_rig,
                    });
                }
                *guard.controller.state_mut() = new_state;
                guard.render_requested = true;
                ctx_ref.shared.wake.notify_one();
                true
            } else {
                false
            }
        };
        // SAFETY: `out_applied` verified non-null.
        unsafe { *out_applied = applied };
        Ok(())
    })
}

/// Atomically writes the current state to `session.json` with an incremented revision.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_session_sync_write(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let (mut session_sync, mut snapshot) = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            (guard.session_sync.clone(), guard.controller.state().clone())
        };
        session_sync
            .write_state(&mut snapshot)
            .map_err(|e| (FcStatus::ErrIo, e.to_string()))?;
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.session_sync = session_sync;
        guard.controller.state_mut().sync_meta = snapshot.sync_meta;
        Ok(())
    })
}

fn is_world_pos_occluded(state: &HeliodonState, wp: [f32; 3]) -> bool {
    let cam_dir = spherical_to_dir(state.camera.yaw_deg, state.camera.pitch_deg);
    let along = wp[0] * cam_dir.x + wp[1] * cam_dir.y + wp[2] * cam_dir.z;
    if along >= 0.0 {
        return false;
    }
    let len_sq = wp[0] * wp[0] + wp[1] * wp[1] + wp[2] * wp[2];
    (len_sq - along * along) < (0.52 * 0.52)
}

/// Alias for `fc_render_snapshot_png`: renders PNG bytes with optional transparent alpha.
///
/// # Safety
/// `ctx`, `out_png_bytes`, and `out_len` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_render_png_rgba(
    ctx: *mut FcContext,
    width_px: u32,
    height_px: u32,
    transparent_bg: bool,
    out_png_bytes: *mut *mut u8,
    out_len: *mut usize,
) -> FcStatus {
    // SAFETY: Caller upholds pointer invariants identically to `fc_render_snapshot_png`.
    unsafe {
        fc_render_snapshot_png(
            ctx,
            width_px,
            height_px,
            transparent_bg,
            out_png_bytes,
            out_len,
        )
    }
}

/// Enqueues an offscreen PNG snapshot on the render thread and returns `job_id` immediately without blocking.
///
/// # Safety
/// `ctx` and `out_job_id` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_snapshot_png_begin(
    ctx: *mut FcContext,
    width_px: u32,
    height_px: u32,
    transparent_bg: bool,
    out_job_id: *mut u64,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_job_id.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_snapshot_png_begin".into()));
        }
        if width_px == 0 || height_px == 0 {
            return Err((FcStatus::ErrInvalidArg, "snapshot width/height must be > 0".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let job_id = ctx_ref.shared.next_snap_id.fetch_add(1, Ordering::Relaxed);
        {
            let mut map = ctx_ref
                .shared
                .async_snapshots
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "async snapshot lock poisoned".into()))?;
            while map.len() >= 8 {
                if let Some(oldest_done) = map
                    .iter()
                    .filter(|(_, v)| v.is_some())
                    .map(|(&k, _)| k)
                    .min()
                {
                    map.remove(&oldest_done);
                } else if let Some(&oldest_any) = map.keys().min() {
                    map.remove(&oldest_any);
                } else {
                    break;
                }
            }
            map.insert(job_id, None);
        }

        let enqueue_res = (|| -> Result<(), (FcStatus, String)> {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            if !guard.worker_alive {
                return Err((FcStatus::ErrGpuInit, "render thread is not running".into()));
            }
            if width_px > guard.max_texture_dim || height_px > guard.max_texture_dim {
                return Err((
                    FcStatus::ErrInvalidArg,
                    format!(
                        "snapshot {width_px}x{height_px} exceeds max texture limit {}",
                        guard.max_texture_dim
                    ),
                ));
            }
            let state = guard.controller.state().clone();
            let skin_override = guard.rig_map.as_ref().map(|rm| {
                build_skinned_matrices(
                    Some(rm),
                    &state.asset.rig_pose_deg,
                    &state.asset.turntable_deg,
                )
            });
            let pending_mesh = guard.pending_mesh.take();
            let pending_slot_ops = std::mem::take(&mut guard.pending_slot_ops);
            let pending_hdri = guard.pending_hdri.take();
            let pending_gobo = guard.pending_gobo.take();
            let pending_matcap = guard.pending_matcap.take();
            let dpr = guard.dpr;
            guard.snapshot_queue.push(SnapshotRequest {
                kind: SnapshotKind::SinglePng,
                state,
                width: width_px,
                height: height_px,
                dpr,
                transparent_bg,
                skin_override,
                pending_mesh,
                pending_slot_ops,
                pending_hdri,
                pending_gobo,
                pending_matcap,
                async_job_id: Some(job_id),
                reply: None,
            });
            ctx_ref.shared.wake.notify_one();
            Ok(())
        })();

        if let Err(err) = enqueue_res {
            if let Ok(mut map) = ctx_ref.shared.async_snapshots.lock() {
                map.remove(&job_id);
            }
            return Err(err);
        }

        // SAFETY: `out_job_id` verified non-null.
        unsafe { *out_job_id = job_id };
        Ok(())
    })
}

/// Polls an async PNG snapshot job without blocking; when `*out_ready` is true, free `*out_png_bytes` via `fc_free_bytes`.
///
/// # Safety
/// `ctx`, `out_ready`, `out_png_bytes`, and `out_len` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_snapshot_png_poll(
    ctx: *mut FcContext,
    job_id: u64,
    out_ready: *mut bool,
    out_png_bytes: *mut *mut u8,
    out_len: *mut usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_ready.is_null() || out_png_bytes.is_null() || out_len.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_snapshot_png_poll".into()));
        }
        // SAFETY: Output pointers verified non-null.
        unsafe {
            *out_ready = false;
            *out_png_bytes = std::ptr::null_mut();
            *out_len = 0;
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let completed = {
            let mut map = ctx_ref
                .shared
                .async_snapshots
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "async snapshot lock poisoned".into()))?;
            match map.get(&job_id) {
                None => return Err((FcStatus::ErrAssetNotFound, format!("unknown snapshot job {job_id}"))),
                Some(None) => return Ok(()),
                Some(Some(_)) => map.remove(&job_id).flatten(),
            }
        };
        let png_bytes = completed.ok_or_else(|| {
            (FcStatus::ErrGpuInit, "missing completed snapshot payload".into())
        })??;
        let len = png_bytes.len();
        let boxed: Box<[u8]> = png_bytes.into_boxed_slice();
        let raw_ptr = Box::into_raw(boxed).cast::<u8>();
        // SAFETY: Output pointers verified non-null.
        unsafe {
            *out_ready = true;
            *out_png_bytes = raw_ptr;
            *out_len = len;
        }
        Ok(())
    })
}

/// O(1) non-stalling eyedropper read from the latest mailbox RGBA8 frame.
///
/// # Safety
/// `ctx` and `out_pixel` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_pick_pixel(
    ctx: *mut FcContext,
    x_px: u32,
    y_px: u32,
    out_pixel: *mut FcPickedPixel,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_pixel.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_pick_pixel".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mb = ctx_ref
            .shared
            .mailbox
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "mailbox lock poisoned".into()))?;
        let picked = pick_pixel_from_rgba8(&mb.rgba8, mb.width_px, mb.height_px, x_px, y_px);
        let out = match picked {
            Some(px) => {
                let mut hex = [0 as c_char; 8];
                for (dst, &b) in hex.iter_mut().zip(px.hex.iter()) {
                    *dst = b as c_char;
                }
                FcPickedPixel {
                    r: px.r,
                    g: px.g,
                    b: px.b,
                    a: px.a,
                    oklab_l_pct: px.oklab_l_pct,
                    h_deg: px.h_deg,
                    s_pct: px.s_pct,
                    l_pct: px.l_pct,
                    hex,
                    valid: true,
                }
            }
            None => FcPickedPixel::default(),
        };
        // SAFETY: `out_pixel` verified non-null.
        unsafe { *out_pixel = out };
        Ok(())
    })
}

/// Begins a coalesced undo/redo drag gesture snapshot.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_begin_gesture(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.controller.begin_gesture();
        Ok(())
    })
}

/// Commits an active undo/redo drag gesture if state actually changed.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_commit_gesture(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.controller.commit_gesture();
        Ok(())
    })
}

/// Undoes the latest gesture/edit checkpoint and schedules redraw if changed.
///
/// # Safety
/// `ctx` must be live; `out_changed` may be null or writable.
#[no_mangle]
pub unsafe extern "C" fn fc_undo(ctx: *mut FcContext, out_changed: *mut bool) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let changed = {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            let changed = guard.controller.undo();
            if changed {
                let snap = guard.controller.state().clone();
                guard.gizmo.sync_immediate(&snap);
                guard.render_requested = true;
                ctx_ref.shared.wake.notify_one();
            }
            changed
        };
        if !out_changed.is_null() {
            // SAFETY: `out_changed` checked non-null.
            unsafe { *out_changed = changed };
        }
        Ok(())
    })
}

/// Redoes the latest undone checkpoint and schedules redraw if changed.
///
/// # Safety
/// `ctx` must be live; `out_changed` may be null or writable.
#[no_mangle]
pub unsafe extern "C" fn fc_redo(ctx: *mut FcContext, out_changed: *mut bool) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let changed = {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            let changed = guard.controller.redo();
            if changed {
                let snap = guard.controller.state().clone();
                guard.gizmo.sync_immediate(&snap);
                guard.render_requested = true;
                ctx_ref.shared.wake.notify_one();
            }
            changed
        };
        if !out_changed.is_null() {
            // SAFETY: `out_changed` checked non-null.
            unsafe { *out_changed = changed };
        }
        Ok(())
    })
}

/// Saves the current camera framing into slot `slot_idx` (`0..3`).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_camera_slot_save(ctx: *mut FcContext, slot_idx: u32) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if slot_idx >= 3 {
            return Err((FcStatus::ErrInvalidArg, format!("camera slot {slot_idx} out of 0..3")));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.controller.save_camera_slot(slot_idx as usize);
        Ok(())
    })
}

/// Recalls camera framing from slot `slot_idx` (`0..3`) and redraws if occupied.
///
/// # Safety
/// `ctx` must be live; `out_recalled` may be null or writable.
#[no_mangle]
pub unsafe extern "C" fn fc_camera_slot_recall(
    ctx: *mut FcContext,
    slot_idx: u32,
    out_recalled: *mut bool,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if slot_idx >= 3 {
            return Err((FcStatus::ErrInvalidArg, format!("camera slot {slot_idx} out of 0..3")));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let recalled = {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            let recalled = guard.controller.recall_camera_slot(slot_idx as usize);
            if recalled {
                guard.render_requested = true;
                ctx_ref.shared.wake.notify_one();
            }
            recalled
        };
        if !out_recalled.is_null() {
            // SAFETY: `out_recalled` checked non-null.
            unsafe { *out_recalled = recalled };
        }
        Ok(())
    })
}

/// Extracts Key/Mid/Shadow preview swatches from RGBA8 bytes without modifying rig lighting yet.
///
/// # Safety
/// `ctx`, `rgba8`, and `out_sample` must be valid pointers for `width * height * 4` bytes.
#[no_mangle]
pub unsafe extern "C" fn fc_sample_canvas_preview(
    ctx: *mut FcContext,
    rgba8: *const u8,
    width: u32,
    height: u32,
    out_sample: *mut FcCanvasSample,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || rgba8.is_null() || out_sample.is_null() {
            return Err((
                FcStatus::ErrNullPtr,
                "null pointer in fc_sample_canvas_preview".into(),
            ));
        }
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| (FcStatus::ErrInvalidArg, "overflow in sample dimensions".into()))?;
        if len == 0 || len > isize::MAX as usize {
            return Err((FcStatus::ErrInvalidArg, "invalid sample dimensions".into()));
        }
        // SAFETY: Caller guarantees `rgba8` is readable for `len` bytes.
        let bytes = unsafe { std::slice::from_raw_parts(rgba8, len) };
        let res = sample_canvas_rgba8(bytes, width, height)
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;

        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            let key_rgb = [res.key_rgba[0], res.key_rgba[1], res.key_rgba[2]];
            let mid_rgb = [res.mid_rgba[0], res.mid_rgba[1], res.mid_rgba[2]];
            let shadow_rgb = [res.shadow_rgba[0], res.shadow_rgba[1], res.shadow_rgba[2]];
            let st = guard.controller.state_mut();
            st.canvas_sample.key_hex = srgb_u8_to_hex(key_rgb);
            st.canvas_sample.mid_hex = srgb_u8_to_hex(mid_rgb);
            st.canvas_sample.shadow_hex = srgb_u8_to_hex(shadow_rgb);
            st.canvas_sample.estimated_kelvin = res.estimated_kelvin;
        }

        // SAFETY: `out_sample` verified non-null.
        unsafe {
            *out_sample = FcCanvasSample {
                key_rgba: res.key_rgba,
                mid_rgba: res.mid_rgba,
                shadow_rgba: res.shadow_rgba,
                estimated_kelvin: res.estimated_kelvin,
                applied_to_rig: false,
            };
        }
        Ok(())
    })
}

/// Applies the most recently previewed canvas swatches onto the active rig (reversible via undo).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_sample_canvas_apply(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let snapshot = guard.controller.state().clone();
        guard.prev_sample_state = Some(snapshot.clone());
        guard.controller.push_undo_checkpoint();

        let key_rgb = linear_rgb_to_srgb_u8(
            hex_to_linear_rgb(&snapshot.canvas_sample.key_hex).unwrap_or([1.0, 1.0, 1.0]),
        );
        let mid_rgb = linear_rgb_to_srgb_u8(
            hex_to_linear_rgb(&snapshot.canvas_sample.mid_hex).unwrap_or([0.5, 0.5, 0.5]),
        );
        let shadow_rgb = linear_rgb_to_srgb_u8(
            hex_to_linear_rgb(&snapshot.canvas_sample.shadow_hex).unwrap_or([0.1, 0.1, 0.12]),
        );
        guard.controller.apply_canvas_sample_hex(
            key_rgb,
            mid_rgb,
            shadow_rgb,
            snapshot.canvas_sample.estimated_kelvin,
            true,
        );
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Restores lighting state saved prior to `fc_sample_canvas_apply`.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_sample_canvas_undo(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        if let Some(prev) = guard.prev_sample_state.take() {
            *guard.controller.state_mut() = prev;
            guard.render_requested = true;
            ctx_ref.shared.wake.notify_one();
        }
        Ok(())
    })
}

/// Sets a `#RRGGBB` color hex string on slot (`0`=Albedo, `1`=SSS scatter, `2`=Hemi sky, `3`=Hemi ground, `4..7`=Light 0..3 tint).
///
/// # Safety
/// `ctx` must be live and `hex_utf8` a valid NUL-terminated `#RRGGBB` string.
#[no_mangle]
pub unsafe extern "C" fn fc_set_color_hex(
    ctx: *mut FcContext,
    color_slot: u32,
    hex_utf8: *const c_char,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `hex_utf8` validated non-null inside `read_c_str`.
        let hex_str = unsafe { read_c_str(hex_utf8)? };
        let linear = hex_to_linear_rgb(hex_str)
            .map_err(|e| (FcStatus::ErrInvalidArg, e))?;
        let normalized = hex_str.to_ascii_uppercase();

        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let st = guard.controller.state_mut();
        match color_slot {
            0 => st.material.albedo_srgb = normalized,
            1 => st.material.sss_scatter_hex = normalized,
            2 => st.lighting.hemisphere.sky_hex = normalized,
            3 => st.lighting.hemisphere.ground_hex = normalized,
            4..=7 => {
                let idx = (color_slot - 4) as usize;
                let light = st
                    .lighting
                    .lights
                    .get_mut(idx)
                    .ok_or_else(|| (FcStatus::ErrInvalidArg, format!("light {idx} absent")))?;
                light.tint_rgb = linear;
                light.color_mode = LightColorMode::Rgb;
            }
            _ => return Err((FcStatus::ErrInvalidArg, format!("unknown color_slot {color_slot}"))),
        }
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Updates diegetic gizmo hover or active drag on pointer move (logical viewport px).
///
/// # Safety
/// `ctx` must be live; `out_redraw` may be null or writable.
#[no_mangle]
pub unsafe extern "C" fn fc_gizmo_pointer_move(
    ctx: *mut FcContext,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
    shift_held: bool,
    alt_held: bool,
    ctrl_held: bool,
    out_redraw: *mut bool,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if !x_logical.is_finite()
            || !y_logical.is_finite()
            || !view_w.is_finite()
            || !view_h.is_finite()
            || view_w <= 0.0
            || view_h <= 0.0
        {
            return Err((FcStatus::ErrInvalidArg, "invalid gizmo viewport/pointer args".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let redraw = {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            let g = &mut *guard;
            let redraw = g.gizmo.pointer_move(
                &mut g.controller,
                &g.cached_mesh,
                x_logical,
                y_logical,
                view_w,
                view_h,
                shift_held,
                alt_held,
                ctrl_held,
            );
            if redraw {
                g.render_requested = true;
                ctx_ref.shared.wake.notify_one();
            }
            redraw
        };
        if !out_redraw.is_null() {
            // SAFETY: `out_redraw` checked non-null.
            unsafe { *out_redraw = redraw };
        }
        Ok(())
    })
}

/// Hit-tests / starts dragging or Place Highlight at `(x_logical, y_logical)`.
///
/// # Safety
/// `ctx` must be live; `out_hit_light` may be null or writable.
#[no_mangle]
pub unsafe extern "C" fn fc_gizmo_pointer_down(
    ctx: *mut FcContext,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
    button: u32,
    shift_held: bool,
    alt_held: bool,
    ctrl_held: bool,
    out_hit_light: *mut i32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if !x_logical.is_finite()
            || !y_logical.is_finite()
            || !view_w.is_finite()
            || !view_h.is_finite()
            || view_w <= 0.0
            || view_h <= 0.0
        {
            return Err((FcStatus::ErrInvalidArg, "invalid gizmo pointer_down args".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let hit = {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            let g = &mut *guard;
            let hit = g.gizmo.pointer_down(
                &mut g.controller,
                &g.cached_mesh,
                x_logical,
                y_logical,
                view_w,
                view_h,
                button,
                shift_held,
                alt_held,
                ctrl_held,
            );
            if hit.is_some() {
                g.render_requested = true;
                ctx_ref.shared.wake.notify_one();
            }
            hit
        };
        if !out_hit_light.is_null() {
            // SAFETY: `out_hit_light` checked non-null.
            unsafe { *out_hit_light = hit.map(|i| i as i32).unwrap_or(-1) };
        }
        Ok(())
    })
}

/// Ends active gizmo drag and commits the coalesced undo gesture.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_gizmo_pointer_up(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let g = &mut *guard;
        let was_dragging = g.gizmo.pointer_up(&mut g.controller);
        if was_dragging || g.gizmo.is_animating() {
            g.render_requested = true;
            ctx_ref.shared.wake.notify_one();
        }
        Ok(())
    })
}

/// Notifies the gizmo controller that the cursor left the viewport (triggers auto-hide fade).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_gizmo_pointer_leave(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let g = &mut *guard;
        if g.gizmo.pointer_leave(g.controller.state()) {
            g.render_requested = true;
            ctx_ref.shared.wake.notify_one();
        }
        Ok(())
    })
}

/// Adjusts the hovered or dragged light's intensity on scroll wheel input.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_gizmo_scroll_intensity(
    ctx: *mut FcContext,
    delta_steps: f32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if !delta_steps.is_finite() {
            return Err((FcStatus::ErrInvalidArg, "non-finite scroll delta".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let g = &mut *guard;
        if g.gizmo.scroll_intensity(&mut g.controller, delta_steps) {
            g.render_requested = true;
            ctx_ref.shared.wake.notify_one();
        }
        Ok(())
    })
}

/// Raycasts onto the 3D mesh under `(x_logical, y_logical)` and aims the selected light highlight there.
///
/// # Safety
/// `ctx` must be live; `out_hit` may be null or writable.
#[no_mangle]
pub unsafe extern "C" fn fc_gizmo_place_highlight(
    ctx: *mut FcContext,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
    out_hit: *mut bool,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if !x_logical.is_finite()
            || !y_logical.is_finite()
            || !view_w.is_finite()
            || !view_h.is_finite()
            || view_w <= 0.0
            || view_h <= 0.0
        {
            return Err((FcStatus::ErrInvalidArg, "invalid place_highlight args".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let hit = {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            let g = &mut *guard;
            let idx = g
                .gizmo
                .selected_idx
                .min(g.controller.state().lighting.lights.len().saturating_sub(1));
            g.controller.begin_gesture();
            let hit = g.gizmo.place_highlight_on_mesh(
                &mut g.controller,
                &g.cached_mesh,
                x_logical,
                y_logical,
                view_w,
                view_h,
                idx,
            );
            g.controller.commit_gesture();
            if hit {
                g.render_requested = true;
                ctx_ref.shared.wake.notify_one();
            }
            hit
        };
        if !out_hit.is_null() {
            // SAFETY: `out_hit` checked non-null.
            unsafe { *out_hit = hit };
        }
        Ok(())
    })
}

/// Advances the 120ms gizmo opacity fade; schedules a redraw ONLY while transitioning so idle stays 0% GPU.
///
/// # Safety
/// `ctx` must be live; `out_animating` may be null or writable.
#[no_mangle]
pub unsafe extern "C" fn fc_gizmo_tick_fade(
    ctx: *mut FcContext,
    dt_ms: f32,
    out_animating: *mut bool,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        if !dt_ms.is_finite() || dt_ms < 0.0 {
            return Err((FcStatus::ErrInvalidArg, "invalid dt_ms".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let animating = {
            let mut guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            let g = &mut *guard;
            let was_animating = g.gizmo.is_animating();
            let still_animating = g.gizmo.tick_fade(g.controller.state(), dt_ms);
            if was_animating || still_animating {
                g.render_requested = true;
                ctx_ref.shared.wake.notify_one();
            }
            still_animating
        };
        if !out_animating.is_null() {
            // SAFETY: `out_animating` checked non-null.
            unsafe { *out_animating = animating };
        }
        Ok(())
    })
}

/// Returns hover/drag readout and projected screen position for tooltip placement.
///
/// # Safety
/// `ctx` and `out_info` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_gizmo_get_hover_info(
    ctx: *const FcContext,
    view_w: f32,
    view_h: f32,
    out_info: *mut FcGizmoHoverInfo,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_info.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_gizmo_get_hover_info".into()));
        }
        if !view_w.is_finite() || !view_h.is_finite() || view_w <= 0.0 || view_h <= 0.0 {
            return Err((FcStatus::ErrInvalidArg, "invalid view dimensions".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let info = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            let st = guard.controller.state();
            let i = guard.gizmo.hover_info(st, view_w, view_h, |wp| {
                is_world_pos_occluded(st, [wp.x, wp.y, wp.z])
            });
            FcGizmoHoverInfo {
                hovered_light_idx: i.hovered_light_idx,
                selected_light_idx: i.selected_light_idx,
                dragging_light_idx: i.dragging_light_idx,
                kind: i.kind,
                kelvin: i.kelvin,
                intensity_pct: i.intensity_pct,
                screen_x: i.screen_x,
                screen_y: i.screen_y,
                occluded: i.occluded,
                visible: i.visible,
            }
        };
        // SAFETY: `out_info` verified non-null.
        unsafe { *out_info = info };
        Ok(())
    })
}

/// Toggles Solo (`S`) state on light `light_idx`.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_gizmo_toggle_solo(ctx: *mut FcContext, light_idx: u32) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let idx = light_idx as usize;
        let len = guard.controller.state().lighting.lights.len();
        if idx >= len {
            return Err((FcStatus::ErrInvalidArg, format!("light_idx {light_idx} out of range")));
        }
        guard.controller.push_undo_checkpoint();
        let next_solo = !guard.controller.state().lighting.lights[idx].solo;
        for (i, l) in guard
            .controller
            .state_mut()
            .lighting
            .lights
            .iter_mut()
            .enumerate()
        {
            l.solo = next_solo && i == idx;
        }
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Toggles Mute state on light `light_idx`.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_gizmo_toggle_mute(ctx: *mut FcContext, light_idx: u32) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let idx = light_idx as usize;
        if idx >= guard.controller.state().lighting.lights.len() {
            return Err((FcStatus::ErrInvalidArg, format!("light_idx {light_idx} out of range")));
        }
        guard.controller.push_undo_checkpoint();
        let muted = &mut guard.controller.state_mut().lighting.lights[idx].muted;
        *muted = !*muted;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Changes light `light_idx` type (`0=Key`, `1=Fill`, `2=Rim`, `3=Area`, `4=Point`).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_gizmo_set_kind(
    ctx: *mut FcContext,
    light_idx: u32,
    kind: u32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        let next_kind = match kind {
            0 => LightKind::Key,
            1 => LightKind::Fill,
            2 => LightKind::Rim,
            3 => LightKind::Area,
            4 => LightKind::Point,
            _ => return Err((FcStatus::ErrInvalidArg, format!("unknown light kind {kind}"))),
        };
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let idx = light_idx as usize;
        if idx >= guard.controller.state().lighting.lights.len() {
            return Err((FcStatus::ErrInvalidArg, format!("light_idx {light_idx} out of range")));
        }
        guard.controller.push_undo_checkpoint();
        guard.controller.state_mut().lighting.lights[idx].kind = next_kind;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

fn enqueue_sync_snapshot(
    ctx: &FcContext,
    kind: SnapshotKind,
    width_px: u32,
    height_px: u32,
    transparent_bg: bool,
) -> Result<Vec<u8>, (FcStatus, String)> {
    let (tx, rx) = mpsc::channel();
    {
        let mut guard = ctx
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        if !guard.worker_alive {
            return Err((FcStatus::ErrGpuInit, "render thread is not running".into()));
        }
        if width_px > guard.max_texture_dim || height_px > guard.max_texture_dim {
            return Err((
                FcStatus::ErrInvalidArg,
                format!(
                    "snapshot {width_px}x{height_px} exceeds max texture limit {}",
                    guard.max_texture_dim
                ),
            ));
        }
        let state = guard.controller.state().clone();
        let skin_override = guard.rig_map.as_ref().map(|rm| {
            build_skinned_matrices(
                Some(rm),
                &state.asset.rig_pose_deg,
                &state.asset.turntable_deg,
            )
        });
        let pending_mesh = guard.pending_mesh.take();
        let pending_slot_ops = std::mem::take(&mut guard.pending_slot_ops);
        let pending_hdri = guard.pending_hdri.take();
        let pending_gobo = guard.pending_gobo.take();
        let pending_matcap = guard.pending_matcap.take();
        let dpr = guard.dpr;
        guard.snapshot_queue.push(SnapshotRequest {
            kind,
            state,
            width: width_px,
            height: height_px,
            dpr,
            transparent_bg,
            skin_override,
            pending_mesh,
            pending_slot_ops,
            pending_hdri,
            pending_gobo,
            pending_matcap,
            async_job_id: None,
            reply: Some(tx),
        });
        ctx.shared.wake.notify_one();
    }
    rx.recv_timeout(Duration::from_secs(15))
        .map_err(|e| (FcStatus::ErrGpuInit, format!("render thread snapshot timeout/closed: {e}")))?
}

unsafe fn write_owned_bytes(
    bytes: Vec<u8>,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) {
    let len = bytes.len();
    let boxed: Box<[u8]> = bytes.into_boxed_slice();
    let raw_ptr = Box::into_raw(boxed).cast::<u8>();
    // SAFETY: Caller verified `out_ptr` and `out_len` are valid non-null pointers.
    *out_ptr = raw_ptr;
    *out_len = len;
}

/// Decodes a custom Gobo PNG mask, builds CPU 2x2 mipmaps, and activates `GoboMode::Custom`.
///
/// # Safety
/// `ctx` must be live; `png_bytes` must be readable for `png_len` bytes; `asset_id_utf8` may be null or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn fc_load_gobo_png(
    ctx: *mut FcContext,
    png_bytes: *const u8,
    png_len: usize,
    asset_id_utf8: *const c_char,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || png_bytes.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_load_gobo_png".into()));
        }
        if png_len == 0 || png_len > isize::MAX as usize {
            return Err((FcStatus::ErrInvalidArg, "invalid png_len in fc_load_gobo_png".into()));
        }
        let asset_id = if asset_id_utf8.is_null() {
            None
        } else {
            // SAFETY: `asset_id_utf8` verified non-null.
            let raw = unsafe { read_c_str(asset_id_utf8)? };
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(sanitize_asset_id(trimmed))
            }
        };
        // SAFETY: `png_bytes` is readable for `png_len` bytes (`<= isize::MAX`).
        let slice = unsafe { std::slice::from_raw_parts(png_bytes, png_len) };
        let chain = build_gobo_mip_chain_from_png(slice)
            .map_err(|e| (FcStatus::ErrInvalidArg, e))?;

        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.pending_gobo = Some(PendingTexOp::Upload(chain));
        let st = guard.controller.state_mut();
        st.lighting.gobo_mode = GoboMode::Custom;
        st.lighting.gobo_asset_id = asset_id;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Clears custom Gobo PNG texture and resets `gobo_mode` to `Off` if currently `Custom`.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_clear_gobo_png(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.pending_gobo = Some(PendingTexOp::Clear);
        let st = guard.controller.state_mut();
        st.lighting.gobo_asset_id = None;
        if st.lighting.gobo_mode == GoboMode::Custom {
            st.lighting.gobo_mode = GoboMode::Off;
        }
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Decodes a custom MatCap PNG sphere image, builds CPU 2x2 mipmaps, and selects custom MatCap (`4`).
///
/// # Safety
/// `ctx` must be live; `png_bytes` must be readable for `png_len` bytes; `asset_id_utf8` may be null or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn fc_load_matcap_png(
    ctx: *mut FcContext,
    png_bytes: *const u8,
    png_len: usize,
    asset_id_utf8: *const c_char,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || png_bytes.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_load_matcap_png".into()));
        }
        if png_len == 0 || png_len > isize::MAX as usize {
            return Err((FcStatus::ErrInvalidArg, "invalid png_len in fc_load_matcap_png".into()));
        }
        let asset_id = if asset_id_utf8.is_null() {
            None
        } else {
            // SAFETY: `asset_id_utf8` verified non-null.
            let raw = unsafe { read_c_str(asset_id_utf8)? };
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(sanitize_asset_id(trimmed))
            }
        };
        // SAFETY: `png_bytes` is readable for `png_len` bytes (`<= isize::MAX`).
        let slice = unsafe { std::slice::from_raw_parts(png_bytes, png_len) };
        let chain = build_matcap_mip_chain_from_png(slice)
            .map_err(|e| (FcStatus::ErrInvalidArg, e))?;

        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.pending_matcap = Some(PendingTexOp::Upload(chain));
        let st = guard.controller.state_mut();
        st.material.preset = MaterialPreset::MatCap;
        st.material.matcap_preset_id = 4;
        st.material.matcap_asset_id = asset_id;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Clears custom MatCap PNG texture and falls back to built-in MatCap `0` if currently `4`.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_clear_matcap_png(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.pending_matcap = Some(PendingTexOp::Clear);
        let st = guard.controller.state_mut();
        st.material.matcap_asset_id = None;
        if st.material.matcap_preset_id == 4 {
            st.material.matcap_preset_id = 0;
        }
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Renders a 3-Slot Contact Sheet PNG (with `heliodon_state_v2` `iTXt`). Free with `fc_free_bytes`.
///
/// # Safety
/// `ctx`, `out_png_bytes`, and `out_len` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_render_contact_sheet_png(
    ctx: *mut FcContext,
    tile_width_px: u32,
    tile_height_px: u32,
    transparent_bg: bool,
    out_png_bytes: *mut *mut u8,
    out_len: *mut usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_png_bytes.is_null() || out_len.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_render_contact_sheet_png".into()));
        }
        if tile_width_px == 0 || tile_height_px == 0 {
            return Err((FcStatus::ErrInvalidArg, "tile dimensions must be > 0".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let png_bytes = enqueue_sync_snapshot(
            ctx_ref,
            SnapshotKind::ContactSheetPng,
            tile_width_px,
            tile_height_px,
            transparent_bg,
        )?;
        // SAFETY: `out_png_bytes` and `out_len` verified non-null.
        unsafe { write_owned_bytes(png_bytes, out_png_bytes, out_len) };
        Ok(())
    })
}

/// Renders a 3-Slot Contact Sheet into tightly packed RGBA8 bytes (`3 * tile_width_px` x `tile_height_px`). Free with `fc_free_bytes`.
///
/// # Safety
/// `ctx`, `out_rgba_bytes`, `out_len`, `out_total_width_px`, and `out_total_height_px` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_render_contact_sheet_rgba(
    ctx: *mut FcContext,
    tile_width_px: u32,
    tile_height_px: u32,
    transparent_bg: bool,
    out_rgba_bytes: *mut *mut u8,
    out_len: *mut usize,
    out_total_width_px: *mut u32,
    out_total_height_px: *mut u32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null()
            || out_rgba_bytes.is_null()
            || out_len.is_null()
            || out_total_width_px.is_null()
            || out_total_height_px.is_null()
        {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_render_contact_sheet_rgba".into()));
        }
        if tile_width_px == 0 || tile_height_px == 0 {
            return Err((FcStatus::ErrInvalidArg, "tile dimensions must be > 0".into()));
        }
        let total_w = tile_width_px
            .checked_mul(3)
            .ok_or_else(|| (FcStatus::ErrInvalidArg, "tile_width_px * 3 overflow".into()))?;
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let rgba = enqueue_sync_snapshot(
            ctx_ref,
            SnapshotKind::ContactSheetRgba,
            tile_width_px,
            tile_height_px,
            transparent_bg,
        )?;
        // SAFETY: Output pointers verified non-null.
        unsafe {
            *out_total_width_px = total_w;
            *out_total_height_px = tile_height_px;
            write_owned_bytes(rgba, out_rgba_bytes, out_len);
        }
        Ok(())
    })
}

/// Parses `heliodon_state_v2` `iTXt` JSON from a PNG byte buffer into `out_buf`.
/// Sets `*out_found = false` cleanly on foreign/corrupt PNGs.
///
/// # Safety
/// `ctx` may be null or live; `png_bytes` readable for `png_len` bytes; `out_buf` null or writable for `buf_len`; `out_written`/`out_found` valid or null.
#[no_mangle]
pub unsafe extern "C" fn fc_parse_png_state_json(
    ctx: *const FcContext,
    png_bytes: *const u8,
    png_len: usize,
    out_buf: *mut c_char,
    buf_len: usize,
    out_written: *mut usize,
    out_found: *mut bool,
) -> FcStatus {
    catch_status(ctx, || {
        if !out_found.is_null() {
            // SAFETY: `out_found` checked non-null.
            unsafe { *out_found = false };
        }
        if !out_written.is_null() {
            // SAFETY: `out_written` checked non-null.
            unsafe { *out_written = 0 };
        }
        if png_bytes.is_null() {
            return Err((FcStatus::ErrNullPtr, "png_bytes is null".into()));
        }
        if png_len == 0 || png_len > isize::MAX as usize {
            return Ok(());
        }
        let avail_assets = if !ctx.is_null() {
            // SAFETY: `ctx` checked non-null.
            let ctx_ref = unsafe { &*ctx };
            ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?
                .loaded_user_assets
                .clone()
        } else {
            Vec::new()
        };
        // SAFETY: `png_bytes` is readable for `png_len` bytes (`<= isize::MAX`).
        let slice = unsafe { std::slice::from_raw_parts(png_bytes, png_len) };
        let Some(state) = parse_png_heliodon_state_with_fallback(slice, &avail_assets) else {
            return Ok(());
        };
        let json = state
            .to_json_string()
            .map_err(|e| (FcStatus::ErrJsonParse, e.to_string()))?;
        if !out_found.is_null() {
            // SAFETY: `out_found` checked non-null.
            unsafe { *out_found = true };
        }
        // SAFETY: Buffer validation handled inside `write_utf8_buf`.
        unsafe { write_utf8_buf(&json, out_buf, buf_len, out_written) }
    })
}

/// Renders an on-demand PNG snapshot with embedded `heliodon_state_v2` `iTXt` metadata. Free with `fc_free_bytes`.
///
/// # Safety
/// `ctx`, `out_png_bytes`, and `out_len` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_export_png_with_state(
    ctx: *mut FcContext,
    width_px: u32,
    height_px: u32,
    transparent_bg: bool,
    out_png_bytes: *mut *mut u8,
    out_len: *mut usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_png_bytes.is_null() || out_len.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_export_png_with_state".into()));
        }
        if width_px == 0 || height_px == 0 {
            return Err((FcStatus::ErrInvalidArg, "snapshot width/height must be > 0".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let png_bytes = enqueue_sync_snapshot(
            ctx_ref,
            SnapshotKind::SinglePngWithState,
            width_px,
            height_px,
            transparent_bg,
        )?;
        // SAFETY: `out_png_bytes` and `out_len` verified non-null.
        unsafe { write_owned_bytes(png_bytes, out_png_bytes, out_len) };
        Ok(())
    })
}

fn queue_ref_photo_rgba(
    ctx_ref: &FcContext,
    w_gpu: u32,
    h_gpu: u32,
    rgba_gpu: Vec<u8>,
) -> Result<(), (FcStatus, String)> {
    let preview = downscale_rgba8_max_dim(&rgba_gpu, w_gpu, h_gpu, 256)
        .map_err(|e| (FcStatus::ErrInvalidArg, e))?;
    let mut guard = ctx_ref
        .shared
        .state
        .lock()
        .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
    guard.ref_photo_preview = Some(preview);
    guard.pending_ref_photo = Some(PendingRefPhotoOp::Upload {
        width: w_gpu,
        height: h_gpu,
        rgba8: rgba_gpu,
    });
    guard.render_requested = true;
    ctx_ref.shared.wake.notify_one();
    Ok(())
}

/// Decodes a reference photo PNG and uploads it to the GPU texture (downscaled <= 2048px).
///
/// # Safety
/// `ctx` must be live; `png_bytes` must be readable for `png_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn fc_load_ref_photo_png(
    ctx: *mut FcContext,
    png_bytes: *const u8,
    png_len: usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || png_bytes.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_load_ref_photo_png".into()));
        }
        if png_len == 0 || png_len > isize::MAX as usize {
            return Err((FcStatus::ErrInvalidArg, "invalid png_len in fc_load_ref_photo_png".into()));
        }
        // SAFETY: `png_bytes` is readable for `png_len` bytes (`<= isize::MAX`).
        let slice = unsafe { std::slice::from_raw_parts(png_bytes, png_len) };
        let (w_gpu, h_gpu, rgba_gpu) =
            decode_ref_photo_png(slice).map_err(|e| (FcStatus::ErrInvalidArg, e))?;
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        queue_ref_photo_rgba(ctx_ref, w_gpu, h_gpu, rgba_gpu)
    })
}

/// Uploads raw sRGB RGBA8 reference photo pixels to the GPU texture (downscaled <= 2048px).
///
/// # Safety
/// `ctx` must be live; `rgba8` must be readable for `width * height * 4` bytes.
#[no_mangle]
pub unsafe extern "C" fn fc_load_ref_photo_rgba(
    ctx: *mut FcContext,
    rgba8: *const u8,
    width: u32,
    height: u32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || rgba8.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_load_ref_photo_rgba".into()));
        }
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| (FcStatus::ErrInvalidArg, "overflow in ref photo dimensions".into()))?;
        if len == 0 || len > isize::MAX as usize {
            return Err((FcStatus::ErrInvalidArg, "invalid ref photo dimensions".into()));
        }
        // SAFETY: Caller guarantees `rgba8` is readable for `len` bytes.
        let slice = unsafe { std::slice::from_raw_parts(rgba8, len) };
        let (w_gpu, h_gpu, rgba_gpu) =
            prepare_ref_photo_rgba8(width, height, slice).map_err(|e| (FcStatus::ErrInvalidArg, e))?;
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        queue_ref_photo_rgba(ctx_ref, w_gpu, h_gpu, rgba_gpu)
    })
}

/// Clears the loaded GPU reference photo texture and CPU preview copy.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_clear_ref_photo(ctx: *mut FcContext) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.ref_photo_preview = None;
        guard.pending_ref_photo = Some(PendingRefPhotoOp::Clear);
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Runs zero-ML OKLab Key/Fill/Ambient + Notan bias analysis on the CPU preview copy (no GPU readback).
///
/// # Safety
/// `ctx` must be live; `out_buf` must be null or writable for `buf_len` bytes; `out_written` valid or null.
#[no_mangle]
pub unsafe extern "C" fn fc_analyze_ref_photo(
    ctx: *const FcContext,
    out_buf: *mut c_char,
    buf_len: usize,
    out_written: *mut usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let (pw, ph, preview) = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            guard
                .ref_photo_preview
                .clone()
                .ok_or_else(|| (FcStatus::ErrAssetNotFound, "no reference photo loaded".into()))?
        };
        let analysis = analyze_ref_photo_lighting_and_value(&preview, pw, ph)
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        let json = serde_json::to_string(&analysis)
            .map_err(|e| (FcStatus::ErrJsonParse, e.to_string()))?;
        // SAFETY: Buffer validation occurs inside `write_utf8_buf`.
        unsafe { write_utf8_buf(&json, out_buf, buf_len, out_written) }
    })
}

/// Estimates camera-relative Heliodon Key Light `(azimuth_deg, elevation_deg)` from `[0, 1]` Highlight & Shadow pins.
///
/// # Safety
/// `ctx`, `out_azimuth_deg`, and `out_elevation_deg` must be valid non-null pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_estimate_key_from_pins(
    ctx: *const FcContext,
    highlight_u: f32,
    highlight_v: f32,
    shadow_u: f32,
    shadow_v: f32,
    is_rim: bool,
    out_azimuth_deg: *mut f32,
    out_elevation_deg: *mut f32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_azimuth_deg.is_null() || out_elevation_deg.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_estimate_key_from_pins".into()));
        }
        if !highlight_u.is_finite()
            || !highlight_v.is_finite()
            || !shadow_u.is_finite()
            || !shadow_v.is_finite()
        {
            return Err((FcStatus::ErrInvalidArg, "non-finite pin coordinates".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let (yaw_deg, pitch_deg, flip_h) = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            let cam = &guard.controller.state().camera;
            (cam.yaw_deg, cam.pitch_deg, cam.flip_h)
        };
        let est = estimate_key_direction_from_pins(
            [highlight_u, highlight_v],
            [shadow_u, shadow_v],
            yaw_deg,
            pitch_deg,
            flip_h,
            is_rim,
        );
        // SAFETY: Output pointers verified non-null.
        unsafe {
            *out_azimuth_deg = est.azimuth_deg;
            *out_elevation_deg = est.elevation_deg;
        }
        Ok(())
    })
}

static TMP_IMPORT_SEQ: AtomicU64 = AtomicU64::new(1);

/// Loads raw mesh bytes (`.glb`/`.gltf`/`.obj`/`.fbx`) into `slot_idx` (`0..=3`).
///
/// # Safety
/// `ctx`, `ext_utf8`, `bytes` must be valid; `asset_id_utf8` may be null or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn fc_load_slot_mesh_bytes(
    ctx: *mut FcContext,
    slot_idx: u32,
    ext_utf8: *const c_char,
    bytes: *const u8,
    bytes_len: usize,
    asset_id_utf8: *const c_char,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || ext_utf8.is_null() || bytes.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_load_slot_mesh_bytes".into()));
        }
        let s_idx = slot_idx as usize;
        if s_idx >= MAX_SCENE_SLOTS {
            return Err((FcStatus::ErrInvalidArg, format!("slot_idx {slot_idx} out of range")));
        }
        if bytes_len == 0 || bytes_len > isize::MAX as usize {
            return Err((FcStatus::ErrInvalidArg, "invalid mesh byte length".into()));
        }
        // SAFETY: `ext_utf8` validated non-null.
        let ext = unsafe { read_c_str(ext_utf8)? }.trim().trim_start_matches('.').to_ascii_lowercase();
        let asset_id = if asset_id_utf8.is_null() {
            format!("slot_{slot_idx}_custom")
        } else {
            // SAFETY: `asset_id_utf8` non-null.
            let raw = unsafe { read_c_str(asset_id_utf8)? };
            if raw.trim().is_empty() {
                format!("slot_{slot_idx}_custom")
            } else {
                sanitize_asset_id(raw)
            }
        };
        // SAFETY: `bytes` readable for `bytes_len` bytes.
        let slice = unsafe { std::slice::from_raw_parts(bytes, bytes_len) };

        let (mesh, hand_rig) = match ext.as_str() {
            "glb" | "gltf" => {
                let (m, _rig, hand_rig, _rep) = load_gltf_slice_full(
                    slice,
                    &asset_id,
                    None,
                    MeshOptimizationBudget::default(),
                )
                .map_err(|e| (FcStatus::ErrIo, e.to_string()))?;
                (m, hand_rig.map(Arc::new))
            }
            "obj" | "fbx" => {
                let seq = TMP_IMPORT_SEQ.fetch_add(1, Ordering::Relaxed);
                let tmp_path = std::env::temp_dir().join(format!(
                    "fc_slot_mesh_{}_{}.{ext}",
                    std::process::id(),
                    seq
                ));
                std::fs::write(&tmp_path, slice)
                    .map_err(|e| (FcStatus::ErrIo, format!("temp write failed: {e}")))?;
                let res = import_mesh_from_file(&tmp_path, Some(&asset_id), None);
                let _ = std::fs::remove_file(&tmp_path);
                let loaded = res.map_err(|e| (FcStatus::ErrIo, e.to_string()))?;
                (loaded.mesh, loaded.hand_rig.map(Arc::new))
            }
            other => {
                return Err((
                    FcStatus::ErrUnsupported,
                    format!("unsupported slot mesh extension '{other}'"),
                ))
            }
        };

        let mesh_arc = Arc::new(mesh);
        let final_id = mesh_arc.asset_id.clone();
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        if !guard.loaded_user_assets.contains(&final_id) {
            guard.loaded_user_assets.push(final_id.clone());
        }
        guard
            .controller
            .set_slot_asset(s_idx, &final_id, Some(&final_id))
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        if s_idx == 0 {
            guard.cached_mesh = Arc::clone(&mesh_arc);
        }
        guard.slot_meshes[s_idx] = Some(Arc::clone(&mesh_arc));
        guard.slot_hand_rigs[s_idx] = hand_rig.clone();
        guard.pending_slot_ops[s_idx] = Some(PendingSlotOp::SetMesh {
            mesh: mesh_arc,
            hand_rig,
        });
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Loads a built-in, procedural, or user-supplied logical `asset_id` into scene slot `0..=3`.
///
/// # Safety
/// `ctx` and `asset_id_utf8` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_load_slot_builtin_asset(
    ctx: *mut FcContext,
    slot_idx: u32,
    asset_id_utf8: *const c_char,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        let s_idx = slot_idx as usize;
        if s_idx >= MAX_SCENE_SLOTS {
            return Err((FcStatus::ErrInvalidArg, format!("slot_idx {slot_idx} out of range")));
        }
        // SAFETY: `asset_id_utf8` validated non-null inside `read_c_str`.
        let asset_id = unsafe { read_c_str(asset_id_utf8)? };
        if !is_valid_logical_asset_id(asset_id) {
            return Err((
                FcStatus::ErrInvalidArg,
                "asset_id must match [A-Za-z0-9_-]{1,128}".into(),
            ));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let (manifest, user_assets_dir) = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            (guard.manifest.clone(), guard.user_assets_dir.clone())
        };
        let (mesh_arc, rig_map, hand_rig) =
            load_asset_shared_fast(&manifest, asset_id, &user_assets_dir)?;
        let resolved_id = mesh_arc.asset_id.clone();

        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard
            .controller
            .set_slot_asset(s_idx, &resolved_id, Some(&resolved_id))
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        if s_idx == 0 {
            guard.rig_map = rig_map;
            guard.cached_mesh = Arc::clone(&mesh_arc);
        }
        guard.slot_meshes[s_idx] = Some(Arc::clone(&mesh_arc));
        guard.slot_hand_rigs[s_idx] = hand_rig.clone();
        guard.pending_slot_ops[s_idx] = Some(PendingSlotOp::SetMesh {
            mesh: mesh_arc,
            hand_rig,
        });
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Clears scene slot `slot_idx` (`0..=3`) and resets any socket links targeting it.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_clear_slot(ctx: *mut FcContext, slot_idx: u32) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        let s_idx = slot_idx as usize;
        if s_idx >= MAX_SCENE_SLOTS {
            return Err((FcStatus::ErrInvalidArg, format!("slot_idx {slot_idx} out of range")));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard
            .controller
            .clear_slot(s_idx)
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        guard.slot_meshes[s_idx] = None;
        guard.slot_hand_rigs[s_idx] = None;
        guard.pending_slot_ops[s_idx] = Some(PendingSlotOp::Clear);
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Sets local `position`, `rotation_deg`, and uniform `scale` for scene slot `0..=3`.
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_set_slot_transform(
    ctx: *mut FcContext,
    slot_idx: u32,
    pos_x: f32,
    pos_y: f32,
    pos_z: f32,
    rot_x_deg: f32,
    rot_y_deg: f32,
    rot_z_deg: f32,
    scale: f32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        let s_idx = slot_idx as usize;
        if s_idx >= MAX_SCENE_SLOTS {
            return Err((FcStatus::ErrInvalidArg, format!("slot_idx {slot_idx} out of range")));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard
            .controller
            .set_slot_transform(
                s_idx,
                [pos_x, pos_y, pos_z],
                [rot_x_deg, rot_y_deg, rot_z_deg],
                scale,
            )
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Attaches or detaches slot `0..=3` to/from a `HandSocketKind` (`0=None, 1=Palm, 2=Pinch`).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_set_slot_socket(
    ctx: *mut FcContext,
    slot_idx: u32,
    socket_kind: u32,
    host_slot_idx: i32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        let s_idx = slot_idx as usize;
        if s_idx >= MAX_SCENE_SLOTS {
            return Err((FcStatus::ErrInvalidArg, format!("slot_idx {slot_idx} out of range")));
        }
        let socket = HandSocketKind::from_u32(socket_kind)
            .ok_or_else(|| (FcStatus::ErrInvalidArg, format!("invalid socket_kind {socket_kind}")))?;
        let host = if host_slot_idx < 0 {
            None
        } else if (host_slot_idx as usize) < MAX_SCENE_SLOTS {
            Some(host_slot_idx as u8)
        } else {
            return Err((
                FcStatus::ErrInvalidArg,
                format!("invalid host_slot_idx {host_slot_idx}"),
            ));
        };
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard
            .controller
            .set_slot_socket(s_idx, socket, host)
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Sets the active selected scene slot (`0..=3`).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_set_active_slot(ctx: *mut FcContext, slot_idx: u32) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard
            .controller
            .set_active_slot(slot_idx as usize)
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Sets the diegetic transform handle mode (`0=None, 1=Move, 2=Rotate, 3=Scale`).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_set_transform_mode(ctx: *mut FcContext, mode: u32) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        let parsed = TransformToolMode::from_u32(mode)
            .ok_or_else(|| (FcStatus::ErrInvalidArg, format!("invalid transform mode {mode}")))?;
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.controller.set_transform_mode(parsed);
        if parsed == TransformToolMode::None {
            guard.active_transform_axis = None;
        }
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Raycasts active 4-slot scene meshes and writes the hit slot (`0..=3`, or `-1` if none).
///
/// # Safety
/// `ctx` and `out_slot_idx` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_pick_scene_slot(
    ctx: *mut FcContext,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
    out_slot_idx: *mut i32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_slot_idx.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_pick_scene_slot".into()));
        }
        if !x_logical.is_finite() || !y_logical.is_finite() || !view_w.is_finite() || !view_h.is_finite() {
            return Err((FcStatus::ErrInvalidArg, "non-finite coords in fc_pick_scene_slot".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let state_snap = guard.controller.state().clone();
        let slot_worlds =
            FormCoreEngine::resolve_slot_world_matrices_from_rigs(&state_snap, &guard.slot_hand_rigs);
        let mesh_refs: [Option<&FormMesh>; MAX_SCENE_SLOTS] =
            std::array::from_fn(|i| guard.slot_meshes[i].as_deref());
        let picked = pick_scene_slot(
            x_logical,
            y_logical,
            view_w,
            view_h,
            &state_snap,
            &mesh_refs,
            &slot_worlds,
        );
        if let Some(slot_u8) = picked {
            let _ = guard.controller.set_active_slot(slot_u8 as usize);
            guard.render_requested = true;
            ctx_ref.shared.wake.notify_one();
        }
        // SAFETY: `out_slot_idx` verified non-null.
        unsafe { *out_slot_idx = picked.map(|s| s as i32).unwrap_or(-1) };
        Ok(())
    })
}

/// Begins dragging a diegetic `Move / Rotate / Scale` axis handle (`0=X, 1=Y, 2=Z`, or `-1` on empty space).
///
/// # Safety
/// `ctx` and `out_axis` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_transform_drag_begin(
    ctx: *mut FcContext,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
    out_axis: *mut i32,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_axis.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_transform_drag_begin".into()));
        }
        if !x_logical.is_finite() || !y_logical.is_finite() || !view_w.is_finite() || !view_h.is_finite() {
            return Err((FcStatus::ErrInvalidArg, "non-finite coords in fc_transform_drag_begin".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let state_snap = guard.controller.state().clone();
        let slot_worlds =
            FormCoreEngine::resolve_slot_world_matrices_from_rigs(&state_snap, &guard.slot_hand_rigs);
        let SharedState {
            ref mut gizmo,
            ref mut controller,
            ..
        } = *guard;
        let axis = gizmo.begin_transform_drag_in_slots(
            controller,
            x_logical,
            y_logical,
            view_w,
            view_h,
            &slot_worlds,
        );
        guard.active_transform_axis = axis.map(|a| a as u8);
        if axis.is_some() {
            guard.render_requested = true;
            ctx_ref.shared.wake.notify_one();
        }
        // SAFETY: `out_axis` verified non-null.
        unsafe { *out_axis = axis.map(|a| a as i32).unwrap_or(-1) };
        Ok(())
    })
}

/// Continues an active diegetic transform drag (`shift_held` enables snapping).
///
/// # Safety
/// `ctx` and `out_changed` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_transform_drag_move(
    ctx: *mut FcContext,
    x_logical: f32,
    y_logical: f32,
    view_w: f32,
    view_h: f32,
    shift_held: bool,
    out_changed: *mut bool,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || out_changed.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_transform_drag_move".into()));
        }
        if !x_logical.is_finite() || !y_logical.is_finite() || !view_w.is_finite() || !view_h.is_finite() {
            return Err((FcStatus::ErrInvalidArg, "non-finite coords in fc_transform_drag_move".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let state_snap = guard.controller.state().clone();
        let slot_worlds =
            FormCoreEngine::resolve_slot_world_matrices_from_rigs(&state_snap, &guard.slot_hand_rigs);
        let SharedState {
            ref mut gizmo,
            ref mut controller,
            ..
        } = *guard;
        let changed = gizmo.update_transform_drag_in_slots(
            controller,
            x_logical,
            y_logical,
            view_w,
            view_h,
            &slot_worlds,
            shift_held,
        );
        if changed {
            guard.render_requested = true;
            ctx_ref.shared.wake.notify_one();
        }
        // SAFETY: `out_changed` verified non-null.
        unsafe { *out_changed = changed };
        Ok(())
    })
}

/// Ends an active diegetic transform drag and commits one coalesced Undo snapshot.
///
/// # Safety
/// `ctx` must be live; `out_committed` may be null or writable.
#[no_mangle]
pub unsafe extern "C" fn fc_transform_drag_end(
    ctx: *mut FcContext,
    out_committed: *mut bool,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        let SharedState {
            ref mut gizmo,
            ref mut controller,
            ..
        } = *guard;
        let committed = gizmo.end_transform_drag(controller);
        guard.active_transform_axis = None;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        if !out_committed.is_null() {
            // SAFETY: `out_committed` checked non-null.
            unsafe { *out_committed = committed };
        }
        Ok(())
    })
}

/// Applies a UTF-8 `HandPoseState` JSON onto the active rig and marks dirty.
///
/// # Safety
/// `ctx` and `json_utf8` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_set_hand_pose_json(
    ctx: *mut FcContext,
    json_utf8: *const c_char,
    json_len: usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() || json_utf8.is_null() {
            return Err((FcStatus::ErrNullPtr, "null pointer in fc_set_hand_pose_json".into()));
        }
        let s = if json_len == 0 {
            // SAFETY: `json_utf8` NUL-terminated when `json_len == 0`.
            unsafe { read_c_str(json_utf8)? }
        } else {
            if json_len > isize::MAX as usize {
                return Err((FcStatus::ErrInvalidArg, "json_len exceeds isize::MAX".into()));
            }
            // SAFETY: `json_utf8` readable for `json_len` bytes.
            let slice = unsafe { std::slice::from_raw_parts(json_utf8.cast::<u8>(), json_len) };
            std::str::from_utf8(slice)
                .map_err(|_| (FcStatus::ErrInvalidUtf8, "invalid UTF-8 JSON".into()))?
        };
        let pose: HandPoseState =
            serde_json::from_str(s).map_err(|e| (FcStatus::ErrJsonParse, e.to_string()))?;
        pose.validate()
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.controller.push_undo_checkpoint();
        guard.controller.state_mut().asset.hand_pose = pose;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Serializes the active `HandPoseState` as UTF-8 JSON into `out_buf`.
///
/// # Safety
/// `ctx` must be live; `out_buf` and `out_written` validated in `write_utf8_buf`.
#[no_mangle]
pub unsafe extern "C" fn fc_get_hand_pose_json(
    ctx: *const FcContext,
    out_buf: *mut c_char,
    buf_len: usize,
    out_written: *mut usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let json = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            serde_json::to_string(&guard.controller.state().asset.hand_pose)
                .map_err(|e| (FcStatus::ErrJsonParse, e.to_string()))?
        };
        // SAFETY: Buffer validation inside `write_utf8_buf`.
        unsafe { write_utf8_buf(&json, out_buf, buf_len, out_written) }
    })
}

/// Applies one of the 8 built-in hand presets (`relaxed`, `open`, `fist`, `point`, `pinch`, `peace`, `grasp`, `cup`).
///
/// # Safety
/// `ctx` and `preset_id_utf8` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_apply_hand_preset(
    ctx: *mut FcContext,
    preset_id_utf8: *const c_char,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `preset_id_utf8` validated inside `read_c_str`.
        let preset_id = unsafe { read_c_str(preset_id_utf8)? };
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.controller.push_undo_checkpoint();
        guard
            .controller
            .state_mut()
            .asset
            .hand_pose
            .apply_preset(preset_id)
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Direct 1D finger drag (`finger_idx` `0..=4`, normal drag = Curl, `shift_held` = Splay/Opposition).
///
/// # Safety
/// `ctx` must be a live `FcContext` pointer.
#[no_mangle]
pub unsafe extern "C" fn fc_hand_finger_drag(
    ctx: *mut FcContext,
    finger_idx: u32,
    delta_y: f32,
    shift_held: bool,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        let finger = HandFinger::from_u8(finger_idx as u8)
            .ok_or_else(|| (FcStatus::ErrInvalidArg, format!("invalid finger_idx {finger_idx}")))?;
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let mut guard = ctx_ref
            .shared
            .state
            .lock()
            .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
        guard.controller.push_undo_checkpoint();
        apply_finger_drag(
            &mut guard.controller.state_mut().asset.hand_pose,
            finger,
            delta_y,
            shift_held,
        )
        .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        guard.render_requested = true;
        ctx_ref.shared.wake.notify_one();
        Ok(())
    })
}

/// Atomically saves the active `HandPoseState` to `<data_dir>/hand_poses/<uuid>.json`.
///
/// # Safety
/// `ctx` and `name_utf8` must be valid; `out_id_buf` must be null or writable for `out_cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn fc_save_custom_hand_pose(
    ctx: *mut FcContext,
    name_utf8: *const c_char,
    out_id_buf: *mut c_char,
    out_cap: usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `name_utf8` validated inside `read_c_str`.
        let name = unsafe { read_c_str(name_utf8)? };
        if !out_id_buf.is_null() && out_cap < 37 {
            return Err((
                FcStatus::ErrBufferTooSmall,
                format!("out_id_buf capacity {out_cap} < 37"),
            ));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let (store, pose) = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            (
                guard.hand_pose_store.clone(),
                guard.controller.state().asset.hand_pose.clone(),
            )
        };
        let saved = store
            .save_atomic(name, &pose)
            .map_err(|e| (FcStatus::ErrInvalidArg, e.to_string()))?;
        if !out_id_buf.is_null() {
            // SAFETY: `out_id_buf` checked non-null and >= 37 bytes.
            unsafe { write_utf8_buf(&saved.id, out_id_buf, out_cap, std::ptr::null_mut())? };
        }
        Ok(())
    })
}

/// Lists all saved custom hand poses from `<data_dir>/hand_poses/` as a UTF-8 JSON array.
///
/// # Safety
/// `ctx` must be live; `out_buf` and `out_written` validated in `write_utf8_buf`.
#[no_mangle]
pub unsafe extern "C" fn fc_list_custom_hand_poses_json(
    ctx: *const FcContext,
    out_buf: *mut c_char,
    buf_len: usize,
    out_written: *mut usize,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let store = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            guard.hand_pose_store.clone()
        };
        let list = store
            .list()
            .map_err(|e| (FcStatus::ErrIo, e.to_string()))?;
        let json = serde_json::to_string(&list)
            .map_err(|e| (FcStatus::ErrJsonParse, e.to_string()))?;
        // SAFETY: Buffer validation inside `write_utf8_buf`.
        unsafe { write_utf8_buf(&json, out_buf, buf_len, out_written) }
    })
}

/// Deletes a saved custom hand pose by ID from `<data_dir>/hand_poses/`.
///
/// # Safety
/// `ctx` and `pose_id_utf8` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn fc_delete_custom_hand_pose(
    ctx: *mut FcContext,
    pose_id_utf8: *const c_char,
) -> FcStatus {
    catch_status(ctx, || {
        if ctx.is_null() {
            return Err((FcStatus::ErrNullPtr, "ctx is null".into()));
        }
        // SAFETY: `pose_id_utf8` validated inside `read_c_str`.
        let pose_id = unsafe { read_c_str(pose_id_utf8)? };
        // SAFETY: `ctx` verified non-null.
        let ctx_ref = unsafe { &*ctx };
        let store = {
            let guard = ctx_ref
                .shared
                .state
                .lock()
                .map_err(|_| (FcStatus::ErrPanicCaught, "state lock poisoned".into()))?;
            guard.hand_pose_store.clone()
        };
        store
            .delete(pose_id)
            .map_err(|e| (FcStatus::ErrIo, e.to_string()))?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;
    use std::io::Cursor;
    use std::time::{Duration, Instant};

    fn make_temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("heliodon_ffi_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_ffi_panic_safety_and_null_guards() {
        assert_eq!(fc_version_abi(), FC_ABI_VERSION);
        // SAFETY: Testing explicit null-pointer defensive returns in FFI tests.
        unsafe {
            assert_eq!(fc_destroy(std::ptr::null_mut()), FcStatus::ErrNullPtr);
            assert_eq!(
                fc_create_offscreen(0, 100, 1.0, std::ptr::null(), std::ptr::null_mut()),
                FcStatus::ErrNullPtr
            );
            assert_eq!(
                fc_apply_state_json(std::ptr::null_mut(), std::ptr::null(), 0),
                FcStatus::ErrNullPtr
            );
            fc_free_bytes(std::ptr::null_mut(), 0);
        }

        // Explicit panic containment check at FFI boundary.
        let status = catch_status(std::ptr::null(), || -> Result<(), (FcStatus, String)> {
            panic!("simulated panic across FFI");
        });
        assert_eq!(status, FcStatus::ErrPanicCaught);

        let dir = make_temp_dir("panic_guards");
        let dir_c = CString::new(dir.to_string_lossy().as_ref()).unwrap();
        let mut ctx: *mut FcContext = std::ptr::null_mut();
        // SAFETY: Valid C strings, output pointer, and intentionally malformed payloads for error testing.
        unsafe {
            assert_eq!(
                fc_create_offscreen(128, 128, 1.0, dir_c.as_ptr(), &mut ctx),
                FcStatus::Ok
            );
            assert!(!ctx.is_null());

            let bad_json = CString::new("{not_valid_json").unwrap();
            assert_eq!(
                fc_apply_state_json(ctx, bad_json.as_ptr(), 0),
                FcStatus::ErrJsonParse
            );

            let bad_utf8: [u8; 3] = [0xff, 0xfe, 0x00];
            assert_eq!(
                fc_load_asset_by_id(ctx, bad_utf8.as_ptr().cast()),
                FcStatus::ErrInvalidUtf8
            );

            let traversal = CString::new("..\\..\\secret").unwrap();
            assert_eq!(
                fc_load_asset_by_id(ctx, traversal.as_ptr()),
                FcStatus::ErrInvalidArg
            );

            assert_eq!(fc_set_param_u32(ctx, 9999, 1), FcStatus::ErrInvalidArg);

            assert_eq!(fc_destroy(ctx), FcStatus::Ok);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_ffi_offscreen_render_347x513_and_png_and_presets() {
        let dir = make_temp_dir("render_347x513");
        let dir_c = CString::new(dir.to_string_lossy().as_ref()).unwrap();
        let mut ctx: *mut FcContext = std::ptr::null_mut();
        // SAFETY: Test owns `ctx`, `rgba`, `info`, `png_ptr`, and C buffers for the scope of the test.
        unsafe {
            assert_eq!(
                fc_create_offscreen(347, 513, 1.25, dir_c.as_ptr(), &mut ctx),
                FcStatus::Ok
            );

            let mut rgba = vec![0_u8; 347 * 513 * 4];
            let mut info = FcFrameInfo::default();
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                assert_eq!(
                    fc_poll_frame_rgba8(ctx, rgba.as_mut_ptr(), rgba.len(), &mut info),
                    FcStatus::Ok
                );
                if info.has_new_frame {
                    break;
                }
                assert!(Instant::now() < deadline, "timed out waiting for offscreen mailbox frame");
                thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(info.width_px, 347);
            assert_eq!(info.height_px, 513);
            assert_eq!(info.stride_bytes, 347 * 4);

            let mut png_ptr: *mut u8 = std::ptr::null_mut();
            let mut png_len: usize = 0;
            assert_eq!(
                fc_render_snapshot_png(ctx, 192, 192, true, &mut png_ptr, &mut png_len),
                FcStatus::Ok
            );
            assert!(!png_ptr.is_null() && png_len > 64);
            let png_slice = std::slice::from_raw_parts(png_ptr, png_len);
            assert_eq!(&png_slice[..8], b"\x89PNG\r\n\x1a\n");

            let decoder = png::Decoder::new(Cursor::new(png_slice));
            let mut reader = decoder.read_info().unwrap();
            let mut decoded = vec![0; reader.output_buffer_size().unwrap()];
            let out_info = reader.next_frame(&mut decoded).unwrap();
            assert_eq!(out_info.width, 192);
            assert_eq!(out_info.height, 192);
            assert_eq!(decoded[3], 0, "top-left corner must be transparent alpha=0");
            fc_free_bytes(png_ptr, png_len);

            let p_name = CString::new("Krita Test Rig").unwrap();
            let p_cat = CString::new("portrait").unwrap();
            let mut id_buf = [0_i8; 64];
            assert_eq!(
                fc_preset_save_atomic(ctx, p_name.as_ptr(), p_cat.as_ptr(), id_buf.as_mut_ptr(), id_buf.len()),
                FcStatus::Ok
            );
            let mut list_buf = vec![0_i8; 4096];
            let mut written: usize = 0;
            assert_eq!(
                fc_preset_list_json(ctx, list_buf.as_mut_ptr(), list_buf.len(), &mut written),
                FcStatus::Ok
            );
            assert!(written > 10);
            assert_eq!(fc_preset_load(ctx, id_buf.as_ptr()), FcStatus::Ok);
            assert_eq!(fc_session_sync_write(ctx), FcStatus::Ok);
            let mut applied = true;
            assert_eq!(fc_session_sync_read(ctx, &mut applied), FcStatus::Ok);
            assert!(!applied, "self-written session must not echo back");
            assert_eq!(fc_preset_delete(ctx, id_buf.as_ptr()), FcStatus::Ok);

            assert_eq!(fc_destroy(ctx), FcStatus::Ok);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_ffi_wave1_ergonomics_async_snapshot_and_gizmo_roundtrip() {
        let dir = make_temp_dir("wave1_ergonomics");
        let dir_c = CString::new(dir.to_string_lossy().as_ref()).unwrap();
        let mut ctx: *mut FcContext = std::ptr::null_mut();
        // SAFETY: Test owns `ctx` and all local output pointers/buffers within scope.
        unsafe {
            assert_eq!(
                fc_create_offscreen(256, 256, 1.0, dir_c.as_ptr(), &mut ctx),
                FcStatus::Ok
            );

            // Wait for initial frame in mailbox.
            let mut rgba = vec![0_u8; 256 * 256 * 4];
            let mut info = FcFrameInfo::default();
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                assert_eq!(
                    fc_poll_frame_rgba8(ctx, rgba.as_mut_ptr(), rgba.len(), &mut info),
                    FcStatus::Ok
                );
                if info.has_new_frame {
                    break;
                }
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(10));
            }

            // Live Eyedropper at center of rendered sphere.
            let mut px = FcPickedPixel::default();
            assert_eq!(fc_pick_pixel(ctx, 128, 128, &mut px), FcStatus::Ok);
            assert!(px.valid);
            assert_eq!(px.hex[0], b'#' as c_char);

            // Camera slot save / orbit / recall + coalesced undo/redo.
            assert_eq!(fc_camera_slot_save(ctx, 0), FcStatus::Ok);
            assert_eq!(fc_begin_gesture(ctx), FcStatus::Ok);
            assert_eq!(fc_camera_orbit(ctx, 0.5, 0.2), FcStatus::Ok);
            assert_eq!(fc_commit_gesture(ctx), FcStatus::Ok);
            let mut changed = false;
            assert_eq!(fc_undo(ctx, &mut changed), FcStatus::Ok);
            assert!(changed);
            assert_eq!(fc_redo(ctx, &mut changed), FcStatus::Ok);
            assert!(changed);
            let mut recalled = false;
            assert_eq!(fc_camera_slot_recall(ctx, 0, &mut recalled), FcStatus::Ok);
            assert!(recalled);

            // Sample Canvas preview/apply/undo.
            let mut sample_img = vec![0_u8; 64 * 64 * 4];
            for (i, px_chunk) in sample_img.chunks_exact_mut(4).enumerate() {
                let is_warm = (i % 4) == 0;
                px_chunk.copy_from_slice(if is_warm {
                    &[230, 140, 80, 255]
                } else {
                    &[252, 252, 252, 255]
                });
            }
            let mut sample_out = FcCanvasSample::default();
            assert_eq!(
                fc_sample_canvas_preview(ctx, sample_img.as_ptr(), 64, 64, &mut sample_out),
                FcStatus::Ok
            );
            assert!(!sample_out.applied_to_rig);
            assert_eq!(fc_sample_canvas_apply(ctx), FcStatus::Ok);
            assert_eq!(fc_sample_canvas_undo(ctx), FcStatus::Ok);

            // Color hex + custom material + bounce + planar toggles.
            let albedo_hex = CString::new("#C47A5A").unwrap();
            assert_eq!(fc_set_color_hex(ctx, 0, albedo_hex.as_ptr()), FcStatus::Ok);
            assert_eq!(fc_set_param_u32(ctx, 101, 4), FcStatus::Ok);
            assert_eq!(fc_set_param_u32(ctx, 111, 1), FcStatus::Ok);
            assert_eq!(fc_set_param_u32(ctx, 116, 1), FcStatus::Ok);
            assert_eq!(fc_set_param_f32(ctx, 17, 0.8), FcStatus::Ok);

            // Gizmo hover/place-highlight/solo/mute/kind + fade settle to idle.
            let mut hit_highlight = false;
            assert_eq!(
                fc_gizmo_place_highlight(ctx, 140.0, 110.0, 256.0, 256.0, &mut hit_highlight),
                FcStatus::Ok
            );
            assert!(hit_highlight);
            let mut redraw = false;
            assert_eq!(
                fc_gizmo_pointer_move(ctx, 100.0, 100.0, 256.0, 256.0, false, false, false, &mut redraw),
                FcStatus::Ok
            );
            let mut hover_info = FcGizmoHoverInfo::default();
            assert_eq!(
                fc_gizmo_get_hover_info(ctx, 256.0, 256.0, &mut hover_info),
                FcStatus::Ok
            );
            let mut animating = true;
            for _ in 0..8 {
                assert_eq!(fc_gizmo_tick_fade(ctx, 30.0, &mut animating), FcStatus::Ok);
            }
            assert!(!animating, "gizmo fade must settle cleanly to 0% idle GPU");
            assert_eq!(fc_gizmo_toggle_solo(ctx, 0), FcStatus::Ok);
            assert_eq!(fc_gizmo_toggle_mute(ctx, 0), FcStatus::Ok);
            assert_eq!(fc_gizmo_toggle_mute(ctx, 0), FcStatus::Ok);
            assert_eq!(fc_gizmo_set_kind(ctx, 0, 3), FcStatus::Ok);
            assert_eq!(fc_gizmo_set_kind(ctx, 0, 0), FcStatus::Ok);
            assert_eq!(fc_gizmo_toggle_mute(ctx, 1), FcStatus::ErrInvalidArg);

            // Non-blocking async PNG snapshot begin/poll.
            let mut job_id = 0_u64;
            assert_eq!(
                fc_snapshot_png_begin(ctx, 128, 128, true, &mut job_id),
                FcStatus::Ok
            );
            let mut ready = false;
            let mut png_ptr: *mut u8 = std::ptr::null_mut();
            let mut png_len = 0_usize;
            let snap_deadline = Instant::now() + Duration::from_secs(10);
            loop {
                assert_eq!(
                    fc_snapshot_png_poll(ctx, job_id, &mut ready, &mut png_ptr, &mut png_len),
                    FcStatus::Ok
                );
                if ready {
                    break;
                }
                assert!(Instant::now() < snap_deadline);
                thread::sleep(Duration::from_millis(5));
            }
            assert!(!png_ptr.is_null() && png_len > 64);
            let png_slice = std::slice::from_raw_parts(png_ptr, png_len);
            assert_eq!(&png_slice[..8], b"\x89PNG\r\n\x1a\n");
            let decoder = png::Decoder::new(Cursor::new(png_slice));
            let mut reader = decoder.read_info().unwrap();
            let mut decoded = vec![0; reader.output_buffer_size().unwrap()];
            let _ = reader.next_frame(&mut decoded).unwrap();
            assert_eq!(decoded[3], 0);
            fc_free_bytes(png_ptr, png_len);

            assert_eq!(fc_destroy(ctx), FcStatus::Ok);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
