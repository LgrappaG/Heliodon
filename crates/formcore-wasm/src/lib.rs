//! `crates/formcore-wasm` — Browser / WebView2 WebGPU viewport driver for Heliodon PC Option A.

#![cfg(target_arch = "wasm32")]

use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;
use wgpu::{
    Backends, DeviceDescriptor, Instance, InstanceDescriptor, InstanceFlags, Limits,
    PowerPreference, PresentMode, RequestAdapterOptions, Surface, SurfaceConfiguration,
    SurfaceTarget, TextureUsages, TextureViewDescriptor,
};

use formcore::capability::{
    probe_adapter_tier, select_surface_format, SurfaceSelection, SurfaceTargetProfile,
};
use formcore::procedural::generate_procedural;
use formcore::state::spherical_to_dir;
use formcore::uniforms::GizmoUniforms;
use formcore::{
    FormCoreEngine, FormMesh, FormVertex, GizmoController, HeliodonState, StateController,
};

#[wasm_bindgen]
pub struct WasmViewport {
    surface: Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_config: SurfaceConfiguration,
    surface_sel: SurfaceSelection,
    engine: FormCoreEngine,
    controller: StateController,
    gizmo: GizmoController,
    cached_mesh: FormMesh,
    dpr: f32,
}

#[wasm_bindgen]
impl WasmViewport {
    pub async fn create(
        canvas: HtmlCanvasElement,
        width_px: u32,
        height_px: u32,
        dpr: f32,
    ) -> Result<WasmViewport, JsValue> {
        let instance = Instance::new(InstanceDescriptor {
            backends: Backends::BROWSER_WEBGPU | Backends::GL,
            flags: InstanceFlags::default(),
            ..InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(SurfaceTarget::Canvas(canvas))
            .map_err(|e| JsValue::from_str(&format!("create_surface failed: {e}")))?;

        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                power_preference: PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| JsValue::from_str(&format!("request_adapter failed: {e}")))?;

        let caps = surface.get_capabilities(&adapter);
        let surface_sel = select_surface_format(&caps.formats)
            .ok_or_else(|| JsValue::from_str("no compatible swapchain format"))?;
        let tier = probe_adapter_tier(&adapter, SurfaceTargetProfile::DesktopOrKrita, false);

        let limits = Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let max_dim = limits.max_texture_dimension_2d.max(64);
        let w = width_px.clamp(64, max_dim);
        let h = height_px.clamp(64, max_dim);
        let clean_dpr = if dpr.is_finite() { dpr.clamp(1.0, 4.0) } else { 1.0 };
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor {
                label: Some("formcore-wasm-device"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                default_queue: Default::default(),
                experimental_features: Default::default(),
                memory_hints: Default::default(),
                trace: Default::default(),
            })
            .await
            .map_err(|e| JsValue::from_str(&format!("request_device failed: {e}")))?;

        let surface_config = SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format: surface_sel.format,
            width: w,
            height: h,
            present_mode: PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: vec![],
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &surface_config);

        let engine = FormCoreEngine::from_surface_device(
            device.clone(),
            queue.clone(),
            tier,
            surface_sel.format,
        )
        .map_err(|e| JsValue::from_str(&format!("engine init failed: {e}")))?;

        Ok(Self {
            surface,
            device,
            queue,
            surface_config,
            surface_sel,
            engine,
            controller: StateController::new(HeliodonState::default()),
            gizmo: GizmoController::default(),
            cached_mesh: generate_procedural("proc_sphere")
                .ok_or_else(|| JsValue::from_str("proc_sphere missing"))?,
            dpr: clean_dpr,
        })
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpr: f32) {
        let max_dim = self.device.limits().max_texture_dimension_2d.max(64);
        let w = width_px.clamp(64, max_dim);
        let h = height_px.clamp(64, max_dim);
        if self.surface_config.width != w || self.surface_config.height != h {
            self.surface_config.width = w;
            self.surface_config.height = h;
            self.surface.configure(&self.device, &self.surface_config);
        }
        self.dpr = if dpr.is_finite() {
            dpr.clamp(1.0, 4.0)
        } else {
            1.0
        };
        self.controller.mark_dirty();
    }

    pub fn apply_state_json(&mut self, json_utf8: &str) -> Result<(), JsValue> {
        self.controller
            .apply_json(json_utf8)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        let next_id = self.controller.state().asset.asset_id.clone();
        if self.cached_mesh.asset_id != next_id {
            if let Some(m) = generate_procedural(&next_id) {
                self.cached_mesh = m;
            }
        }
        self.gizmo.sync_immediate(self.controller.state());
        Ok(())
    }

    pub fn set_mesh_binary(
        &mut self,
        asset_id: &str,
        vertices_bytes: &[u8],
        indices_bytes: &[u8],
    ) -> Result<(), JsValue> {
        if !formcore::state::is_valid_logical_asset_id(asset_id) {
            return Err(JsValue::from_str("invalid logical asset_id"));
        }
        let v_size = std::mem::size_of::<FormVertex>();
        if vertices_bytes.is_empty()
            || !vertices_bytes.len().is_multiple_of(v_size)
            || indices_bytes.is_empty()
            || !indices_bytes.len().is_multiple_of(4)
        {
            return Err(JsValue::from_str("invalid binary FormMesh buffer length"));
        }
        let vertices: Vec<FormVertex> = match bytemuck::try_cast_slice(vertices_bytes) {
            Ok(slice) => slice.to_vec(),
            Err(_) => vertices_bytes
                .chunks_exact(v_size)
                .map(bytemuck::pod_read_unaligned)
                .collect(),
        };
        let indices: Vec<u32> = match bytemuck::try_cast_slice(indices_bytes) {
            Ok(slice) => slice.to_vec(),
            Err(_) => indices_bytes
                .chunks_exact(4)
                .map(bytemuck::pod_read_unaligned)
                .collect(),
        };
        if !indices.iter().all(|&i| (i as usize) < vertices.len()) {
            return Err(JsValue::from_str("mesh index out of vertex bounds"));
        }
        let mesh = FormMesh::new(asset_id, vertices, indices);
        self.engine
            .set_mesh(&mesh)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.cached_mesh = mesh;
        self.controller.state_mut().asset.asset_id = asset_id.to_string();
        self.controller.mark_dirty();
        Ok(())
    }

    pub fn set_custom_hdri(
        &mut self,
        width: u32,
        height: u32,
        rgba32f_bytes: &[u8],
    ) -> Result<(), JsValue> {
        let expected_bytes = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(16))
            .ok_or_else(|| JsValue::from_str("HDRI dimensions overflow"))?;
        if expected_bytes == 0 || rgba32f_bytes.len() != expected_bytes {
            return Err(JsValue::from_str("invalid RGBA32F HDRI byte length"));
        }
        let pixels: Vec<[f32; 4]> = rgba32f_bytes
            .chunks_exact(16)
            .map(|c| {
                [
                    f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                    f32::from_le_bytes([c[4], c[5], c[6], c[7]]),
                    f32::from_le_bytes([c[8], c[9], c[10], c[11]]),
                    f32::from_le_bytes([c[12], c[13], c[14], c[15]]),
                ]
            })
            .collect();
        self.engine
            .set_custom_hdri(width, height, &pixels)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.controller.mark_dirty();
        Ok(())
    }

    pub fn export_state_json(&self) -> Result<String, JsValue> {
        self.controller
            .export_json()
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn orbit(&mut self, delta_yaw_rad: f32, delta_pitch_rad: f32) {
        if !delta_yaw_rad.is_finite() || !delta_pitch_rad.is_finite() {
            return;
        }
        self.controller.orbit_camera(delta_yaw_rad, delta_pitch_rad);
    }

    pub fn zoom(&mut self, delta_zoom: f32) {
        if !delta_zoom.is_finite() {
            return;
        }
        self.controller.zoom_camera(delta_zoom);
    }

    pub fn pan(&mut self, delta_x: f32, delta_y: f32) {
        if !delta_x.is_finite() || !delta_y.is_finite() {
            return;
        }
        self.controller.pan_camera(delta_x, delta_y);
    }

    pub fn reset_camera(&mut self) {
        self.controller.reset_camera();
    }

    pub fn begin_gesture(&mut self) {
        self.controller.begin_gesture();
    }

    pub fn commit_gesture(&mut self) {
        self.controller.commit_gesture();
    }

    pub fn undo(&mut self) -> bool {
        let changed = self.controller.undo();
        if changed {
            self.gizmo.sync_immediate(self.controller.state());
        }
        changed
    }

    pub fn redo(&mut self) -> bool {
        let changed = self.controller.redo();
        if changed {
            self.gizmo.sync_immediate(self.controller.state());
        }
        changed
    }

    #[allow(clippy::too_many_arguments)]
    pub fn gizmo_pointer_move(
        &mut self,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        shift_held: bool,
        alt_held: bool,
        ctrl_held: bool,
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
        let redraw = self.gizmo.pointer_move(
            &mut self.controller,
            &self.cached_mesh,
            x_logical,
            y_logical,
            view_w,
            view_h,
            shift_held,
            alt_held,
            ctrl_held,
        );
        if redraw {
            self.controller.mark_dirty();
        }
        redraw
    }

    #[allow(clippy::too_many_arguments)]
    pub fn gizmo_pointer_down(
        &mut self,
        x_logical: f32,
        y_logical: f32,
        view_w: f32,
        view_h: f32,
        button: u32,
        shift_held: bool,
        alt_held: bool,
        ctrl_held: bool,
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
        let hit = self.gizmo.pointer_down(
            &mut self.controller,
            &self.cached_mesh,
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
            self.controller.mark_dirty();
        }
        hit.map(|i| i as i32).unwrap_or(-1)
    }

    pub fn gizmo_pointer_up(&mut self) -> bool {
        let was_dragging = self.gizmo.pointer_up(&mut self.controller);
        if was_dragging || self.gizmo.is_animating() {
            self.controller.mark_dirty();
        }
        was_dragging
    }

    pub fn gizmo_pointer_leave(&mut self) -> bool {
        let changed = self.gizmo.pointer_leave(self.controller.state());
        if changed {
            self.controller.mark_dirty();
        }
        changed
    }

    pub fn gizmo_scroll_intensity(&mut self, delta_steps: f32) -> bool {
        if !delta_steps.is_finite() {
            return false;
        }
        let changed = self.gizmo.scroll_intensity(&mut self.controller, delta_steps);
        if changed {
            self.controller.mark_dirty();
        }
        changed
    }

    pub fn gizmo_place_highlight(
        &mut self,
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
        let idx = self
            .gizmo
            .selected_idx
            .min(self.controller.state().lighting.lights.len().saturating_sub(1));
        self.controller.begin_gesture();
        let hit = self.gizmo.place_highlight_on_mesh(
            &mut self.controller,
            &self.cached_mesh,
            x_logical,
            y_logical,
            view_w,
            view_h,
            idx,
        );
        self.controller.commit_gesture();
        if hit {
            self.controller.mark_dirty();
        }
        hit
    }

    pub fn gizmo_tick_fade(&mut self, dt_ms: f32) -> bool {
        if !dt_ms.is_finite() || dt_ms < 0.0 {
            return false;
        }
        let was_animating = self.gizmo.is_animating();
        let still_animating = self.gizmo.tick_fade(self.controller.state(), dt_ms);
        if was_animating || still_animating {
            self.controller.mark_dirty();
        }
        still_animating
    }

    pub fn gizmo_hover_info_json(&self, view_w: f32, view_h: f32) -> String {
        let w = if view_w.is_finite() { view_w.max(1.0) } else { 1.0 };
        let h = if view_h.is_finite() { view_h.max(1.0) } else { 1.0 };
        let st = self.controller.state();
        let cam_dir = spherical_to_dir(st.camera.yaw_deg, st.camera.pitch_deg);
        let info = self.gizmo.hover_info(st, w, h, |wp| {
            let along = wp.dot(cam_dir);
            if along >= 0.0 {
                return false;
            }
            (wp.length_squared() - along * along) < (0.52 * 0.52)
        });
        format!(
            "{{\"hovered_light_idx\":{},\"selected_light_idx\":{},\"dragging_light_idx\":{},\"kind\":{},\"kelvin\":{},\"intensity_pct\":{},\"screen_x\":{:.2},\"screen_y\":{:.2},\"occluded\":{},\"visible\":{}}}",
            info.hovered_light_idx,
            info.selected_light_idx,
            info.dragging_light_idx,
            info.kind,
            info.kelvin,
            info.intensity_pct,
            info.screen_x,
            info.screen_y,
            info.occluded,
            info.visible
        )
    }

    /// Event-driven dirty render: returns `true` if a frame was rendered, `false` when idle (0% GPU).
    pub fn render_if_dirty(&mut self) -> Result<bool, JsValue> {
        if !self.controller.take_dirty() {
            return Ok(false);
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                self.controller.mark_dirty();
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.surface_config);
                match self.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(f)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
                    wgpu::CurrentSurfaceTexture::Timeout
                    | wgpu::CurrentSurfaceTexture::Occluded => {
                        self.controller.mark_dirty();
                        return Ok(false);
                    }
                    other => {
                        return Err(JsValue::from_str(&format!(
                            "surface acquire failed after reconfigure: {other:?}"
                        )));
                    }
                }
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(JsValue::from_str("surface validation error"));
            }
        };
        let view = frame.texture.create_view(&TextureViewDescriptor::default());
        let st = self.controller.state();
        let gizmo_pair: Option<(GizmoUniforms, GizmoUniforms)> = if st.ui.gizmos_visible {
            Some((
                self.gizmo.build_gizmo_uniforms(st, 0),
                self.gizmo.build_gizmo_uniforms(st, 1),
            ))
        } else {
            None
        };
        let gizmo_ref = gizmo_pair.as_ref().map(|(f, b)| (f, b));
        self.engine
            .render_full_to_view(
                st,
                None,
                gizmo_ref,
                &view,
                self.surface_config.width,
                self.surface_config.height,
                self.dpr,
                self.surface_sel.output_needs_srgb_encode,
            )
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.queue.present(frame);
        Ok(true)
    }
}
