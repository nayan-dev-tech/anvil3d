//! Reactive desktop shell (`egui`/`eframe` over shared `wgpu` 30 device).
//!
//! Redraw-only-on-change: idle CPU stays ~0% when no input or animation is active.

use anvil3d_core::{
    Command, Handle, LightKind, Material, Object, ObjectKind, OrbitCamera, PrimitiveKind, Scene,
    SceneSnapshot, ShadeMode, Telemetry, UndoStack, process_rss_mb,
};
use anvil3d_render::{DEFAULT_DEPTH_FORMAT, FrameInput, GizmoDrawMode, RenderOptions, Renderer};
use eframe::egui_wgpu;
use glam::Vec3;
use std::sync::{Arc, Mutex};
use std::time::Instant;

struct ViewportCallback {
    scene: Arc<Scene>,
    camera: OrbitCamera,
    options: RenderOptions,
    stats_out: Arc<Mutex<(u32, u64, f32)>>,
}

impl egui_wgpu::CallbackTrait for ViewportCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen_descriptor: &egui_wgpu::ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let width = screen_descriptor.size_in_pixels[0].max(1);
        let height = screen_descriptor.size_in_pixels[1].max(1);
        if let Some(renderer) = callback_resources.get_mut::<Renderer>() {
            renderer.prepare(
                device,
                queue,
                FrameInput {
                    width,
                    height,
                    scene: &self.scene,
                    camera: &self.camera,
                    options: self.options,
                },
            );
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        let t0 = Instant::now();
        if let Some(renderer) = callback_resources.get::<Renderer>() {
            let stats = renderer.draw_into_pass(render_pass, self.options);
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            if let Ok(mut out) = self.stats_out.lock() {
                *out = (stats.draw_calls, stats.triangles, ms);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModalAxis {
    None,
    X,
    Y,
    Z,
}

struct ModalTransform {
    kind: GizmoDrawMode,
    axis: ModalAxis,
    target: Handle<Object>,
    before_snapshot: SceneSnapshot,
    start_cursor: egui::Pos2,
    start_translation: Vec3,
    start_euler: Vec3,
    start_scale: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileDialogMode {
    Open,
    Save,
}

pub struct AnvilApp {
    scene: Scene,
    undo: UndoStack,
    camera: OrbitCamera,
    shade_mode: ShadeMode,
    gizmo_mode: GizmoDrawMode,
    show_grid: bool,
    show_hud: bool,
    show_history: bool,
    show_search: bool,
    search_query: String,
    file_dialog: Option<FileDialogMode>,
    file_path_buf: String,
    current_file: Option<String>,
    status_msg: String,
    modal_tf: Option<ModalTransform>,
    inspector_snapshot: Option<SceneSnapshot>,
    viewport_stats: Arc<Mutex<(u32, u64, f32)>>,
    telemetry: Telemetry,
    last_rss_mb: f64,
    last_rss_sample: Instant,
    scene_arc_cache: Arc<Scene>,
    scene_dirty_for_gpu: bool,
}

impl AnvilApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        process_start: Instant,
        open_path: Option<String>,
    ) -> Self {
        let mut telemetry = Telemetry::new(process_start);
        telemetry.mark_window_ready();

        let mut scene = Scene::default_startup();
        let mut status_msg = "Ready — Milestone 1 (Z-up, downlevel wgpu)".to_string();
        let mut current_file = None;

        if let Some(p) = open_path {
            match Scene::load_from_file(&p) {
                Ok(loaded) => {
                    scene = loaded;
                    status_msg = format!("Opened {p}");
                    current_file = Some(p);
                }
                Err(e) => {
                    status_msg = format!("Failed to open {p}: {e}");
                }
            }
        }

        if let Some(render_state) = &cc.wgpu_render_state {
            let info = render_state.adapter.get_info();
            let label = format!("{} ({:?})", info.name, info.backend);
            telemetry.mark_gpu_ready(label);
            let depth_fmt =
                egui_wgpu::depth_format_from_bits(24, 0).unwrap_or(DEFAULT_DEPTH_FORMAT);
            let renderer =
                Renderer::new(&render_state.device, render_state.target_format, depth_fmt);
            render_state
                .renderer
                .write()
                .callback_resources
                .insert(renderer);
        }

        // Clean dark studio theme optimized for readability & calm contrast.
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(28, 30, 35);
        visuals.window_fill = egui::Color32::from_rgb(32, 34, 40);
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(44, 47, 54);
        visuals.selection.bg_fill = egui::Color32::from_rgb(218, 120, 36);
        cc.egui_ctx.set_visuals(visuals);

        let scene_arc_cache = Arc::new(scene.clone());

        Self {
            scene,
            undo: UndoStack::new(128),
            camera: OrbitCamera::default(),
            shade_mode: ShadeMode::RenderedPbr,
            gizmo_mode: GizmoDrawMode::Move,
            show_grid: true,
            show_hud: true,
            show_history: false,
            show_search: false,
            search_query: String::new(),
            file_dialog: None,
            file_path_buf: "scene.anvil".to_string(),
            current_file,
            status_msg,
            modal_tf: None,
            inspector_snapshot: None,
            viewport_stats: Arc::new(Mutex::new((0, 0, 0.0))),
            telemetry,
            last_rss_mb: process_rss_mb(),
            last_rss_sample: Instant::now(),
            scene_arc_cache,
            scene_dirty_for_gpu: true,
        }
    }

    fn run_cmd(&mut self, cmd: Command) {
        let label = cmd.label();
        match cmd.execute(&mut self.scene, &mut self.undo) {
            Ok(diff) => {
                self.scene_dirty_for_gpu = true;
                self.status_msg = format!("{label}: {}", diff.summary());
            }
            Err(e) => {
                self.status_msg = format!("Error: {e}");
            }
        }
    }

    fn focus_selection(&mut self) {
        if let Some(aabb) = self.scene.focus_bounds() {
            self.camera.focus_aabb(aabb);
            self.status_msg = "Focused camera".to_string();
        }
    }

    fn handle_global_shortcuts(&mut self, ctx: &egui::Context) {
        if self.file_dialog.is_some() || ctx.egui_wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.file_dialog = None;
                self.show_search = false;
            }
            return;
        }

        ctx.input(|i| {
            if i.modifiers.command && i.key_pressed(egui::Key::Z) {
                if i.modifiers.shift {
                    if let Some(lbl) = self.undo.redo(&mut self.scene) {
                        self.scene_dirty_for_gpu = true;
                        self.status_msg = format!("Redo: {lbl}");
                    }
                } else if let Some(lbl) = self.undo.undo(&mut self.scene) {
                    self.scene_dirty_for_gpu = true;
                    self.status_msg = format!("Undo: {lbl}");
                }
            } else if i.modifiers.command && i.key_pressed(egui::Key::Y) {
                if let Some(lbl) = self.undo.redo(&mut self.scene) {
                    self.scene_dirty_for_gpu = true;
                    self.status_msg = format!("Redo: {lbl}");
                }
            } else if i.modifiers.command && i.key_pressed(egui::Key::S) {
                if let Some(path) = self.current_file.clone() {
                    match self.scene.save_to_file(&path) {
                        Ok(()) => self.status_msg = format!("Saved {path}"),
                        Err(e) => self.status_msg = format!("Save failed: {e}"),
                    }
                } else {
                    self.file_dialog = Some(FileDialogMode::Save);
                }
            } else if i.modifiers.command && i.key_pressed(egui::Key::O) {
                self.file_dialog = Some(FileDialogMode::Open);
            } else if i.key_pressed(egui::Key::F3) {
                self.show_search = !self.show_search;
                self.search_query.clear();
            } else if i.key_pressed(egui::Key::Home) || i.key_pressed(egui::Key::Period) {
                self.focus_selection();
            } else if i.key_pressed(egui::Key::X) && self.modal_tf.is_none()
                || i.key_pressed(egui::Key::Delete)
            {
                let targets: Vec<_> = self.scene.selection.iter().copied().collect();
                if !targets.is_empty() {
                    self.run_cmd(Command::DeleteObjects { targets });
                }
            } else if i.modifiers.shift && i.key_pressed(egui::Key::D) {
                let targets: Vec<_> = self.scene.selection.iter().copied().collect();
                if !targets.is_empty() {
                    self.run_cmd(Command::DuplicateObjects { targets });
                }
            } else if i.key_pressed(egui::Key::Z) {
                self.shade_mode = if self.shade_mode == ShadeMode::Wireframe {
                    ShadeMode::RenderedPbr
                } else {
                    ShadeMode::Wireframe
                };
                self.status_msg = format!("Shade: {}", self.shade_mode.label());
            }

            // Modal G/R/S transform start & axis lock.
            if let Some(modal) = &mut self.modal_tf {
                if i.key_pressed(egui::Key::X) {
                    modal.axis = ModalAxis::X;
                } else if i.key_pressed(egui::Key::Y) {
                    modal.axis = ModalAxis::Y;
                } else if i.key_pressed(egui::Key::Z) {
                    modal.axis = ModalAxis::Z;
                } else if i.key_pressed(egui::Key::Escape) {
                    let snap = modal.before_snapshot.clone();
                    snap.restore_into(&mut self.scene);
                    self.scene_dirty_for_gpu = true;
                    self.modal_tf = None;
                    self.status_msg = "Transform cancelled".to_string();
                } else if i.key_pressed(egui::Key::Enter) {
                    let snap = modal.before_snapshot.clone();
                    let diff = self.undo.commit_snapshot(snap, &self.scene);
                    self.modal_tf = None;
                    self.status_msg = format!("Transform committed ({})", diff.summary());
                }
            } else {
                let start_kind = if i.key_pressed(egui::Key::G) {
                    Some(GizmoDrawMode::Move)
                } else if i.key_pressed(egui::Key::R) {
                    Some(GizmoDrawMode::Rotate)
                } else if i.key_pressed(egui::Key::S) && !i.modifiers.command {
                    Some(GizmoDrawMode::Scale)
                } else {
                    None
                };
                if let Some(kind) = start_kind {
                    self.gizmo_mode = kind;
                    if let (Some(target), Some(cursor)) =
                        (self.scene.active_object, i.pointer.hover_pos())
                        && let Some(obj) = self.scene.objects.get(target)
                    {
                        self.modal_tf = Some(ModalTransform {
                            kind,
                            axis: ModalAxis::None,
                            target,
                            before_snapshot: SceneSnapshot::capture(&self.scene, "Transform"),
                            start_cursor: cursor,
                            start_translation: obj.transform.translation,
                            start_euler: obj.transform.euler_degrees(),
                            start_scale: obj.transform.scale,
                        });
                        self.status_msg =
                            "Transform active (X/Y/Z axis · LMB/Enter confirm · RMB/Esc cancel)"
                                .to_string();
                    }
                }
            }
        });
    }

    fn update_modal_transform(&mut self, ctx: &egui::Context) {
        let Some(modal) = &mut self.modal_tf else {
            return;
        };
        let (cursor, confirm, cancel) = ctx.input(|i| {
            (
                i.pointer.hover_pos(),
                i.pointer.primary_clicked(),
                i.pointer.secondary_clicked(),
            )
        });
        if cancel {
            let snap = modal.before_snapshot.clone();
            snap.restore_into(&mut self.scene);
            self.scene_dirty_for_gpu = true;
            self.modal_tf = None;
            self.status_msg = "Transform cancelled".to_string();
            return;
        }
        if confirm {
            let snap = modal.before_snapshot.clone();
            let diff = self.undo.commit_snapshot(snap, &self.scene);
            self.modal_tf = None;
            self.status_msg = format!("Transform committed ({})", diff.summary());
            return;
        }
        if let Some(pos) = cursor {
            let delta = pos - modal.start_cursor;
            let right = self.camera.right();
            let up = self.camera.up();
            let world_delta = (right * delta.x - up * delta.y) * (self.camera.distance * 0.0022);
            if let Some(obj) = self.scene.objects.get_mut(modal.target) {
                match modal.kind {
                    GizmoDrawMode::Move => {
                        let d = match modal.axis {
                            ModalAxis::None => world_delta,
                            ModalAxis::X => Vec3::new(world_delta.x, 0.0, 0.0),
                            ModalAxis::Y => Vec3::new(0.0, world_delta.y, 0.0),
                            ModalAxis::Z => {
                                Vec3::new(0.0, 0.0, -delta.y * self.camera.distance * 0.0022)
                            }
                        };
                        obj.transform.translation = modal.start_translation + d;
                    }
                    GizmoDrawMode::Rotate => {
                        let deg = delta.x * 0.6;
                        let mut e = modal.start_euler;
                        match modal.axis {
                            ModalAxis::None | ModalAxis::Z => e.z += deg,
                            ModalAxis::X => e.x += deg,
                            ModalAxis::Y => e.y += deg,
                        }
                        obj.transform.set_euler_degrees(e);
                    }
                    GizmoDrawMode::Scale => {
                        let factor = (1.0 + delta.x * 0.006).clamp(0.05, 20.0);
                        let mut s = modal.start_scale;
                        match modal.axis {
                            ModalAxis::None => s *= factor,
                            ModalAxis::X => s.x *= factor,
                            ModalAxis::Y => s.y *= factor,
                            ModalAxis::Z => s.z *= factor,
                        }
                        obj.transform.scale = s;
                    }
                    GizmoDrawMode::None => {}
                }
                self.scene_dirty_for_gpu = true;
            }
        }
    }

    fn draw_top_menu(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.strong("Anvil3D");
            ui.separator();

            ui.menu_button("File", |ui| {
                if ui.button("New Default Scene").clicked() {
                    self.scene = Scene::default_startup();
                    self.undo.clear();
                    self.current_file = None;
                    self.scene_dirty_for_gpu = true;
                    self.status_msg = "New default scene".to_string();
                    ui.close();
                }
                if ui.button("Open .anvil...  (Ctrl+O)").clicked() {
                    self.file_dialog = Some(FileDialogMode::Open);
                    ui.close();
                }
                if ui.button("Save  (Ctrl+S)").clicked() {
                    if let Some(p) = self.current_file.clone() {
                        match self.scene.save_to_file(&p) {
                            Ok(()) => self.status_msg = format!("Saved {p}"),
                            Err(e) => self.status_msg = format!("Save failed: {e}"),
                        }
                    } else {
                        self.file_dialog = Some(FileDialogMode::Save);
                    }
                    ui.close();
                }
                if ui.button("Save As...").clicked() {
                    self.file_dialog = Some(FileDialogMode::Save);
                    ui.close();
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.menu_button("Add", |ui| {
                for kind in PrimitiveKind::ALL {
                    if ui.button(kind.display_name()).clicked() {
                        self.run_cmd(Command::AddPrimitive {
                            kind: *kind,
                            location: [0.0, 0.0, 1.0],
                        });
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Sun Light").clicked() {
                    self.run_cmd(Command::AddLight {
                        kind: LightKind::Sun,
                        location: [4.0, -4.0, 6.0],
                    });
                    ui.close();
                }
            });

            ui.menu_button("Edit", |ui| {
                let can_u = self.undo.can_undo();
                let can_r = self.undo.can_redo();
                if ui
                    .add_enabled(can_u, egui::Button::new("Undo  (Ctrl+Z)"))
                    .clicked()
                {
                    if let Some(l) = self.undo.undo(&mut self.scene) {
                        self.scene_dirty_for_gpu = true;
                        self.status_msg = format!("Undo: {l}");
                    }
                    ui.close();
                }
                if ui
                    .add_enabled(can_r, egui::Button::new("Redo  (Ctrl+Shift+Z)"))
                    .clicked()
                {
                    if let Some(l) = self.undo.redo(&mut self.scene) {
                        self.scene_dirty_for_gpu = true;
                        self.status_msg = format!("Redo: {l}");
                    }
                    ui.close();
                }
                ui.separator();
                if ui.button("Duplicate  (Shift+D)").clicked() {
                    let targets: Vec<_> = self.scene.selection.iter().copied().collect();
                    if !targets.is_empty() {
                        self.run_cmd(Command::DuplicateObjects { targets });
                    }
                    ui.close();
                }
                if ui.button("Delete  (X)").clicked() {
                    let targets: Vec<_> = self.scene.selection.iter().copied().collect();
                    if !targets.is_empty() {
                        self.run_cmd(Command::DeleteObjects { targets });
                    }
                    ui.close();
                }
            });

            ui.menu_button("View", |ui| {
                for mode in ShadeMode::ALL {
                    if ui
                        .selectable_label(self.shade_mode == *mode, mode.label())
                        .clicked()
                    {
                        self.shade_mode = *mode;
                        ui.close();
                    }
                }
                ui.separator();
                ui.checkbox(&mut self.show_grid, "Show Grid & Axes");
                ui.checkbox(&mut self.show_hud, "Show Performance HUD");
                ui.checkbox(&mut self.show_history, "Show Undo History");
                if ui.button("Focus Selection  (Home)").clicked() {
                    self.focus_selection();
                    ui.close();
                }
                if ui.button("Reset Camera").clicked() {
                    self.camera = OrbitCamera::default();
                    ui.close();
                }
            });
        });
    }

    fn draw_tool_strip(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            for (mode, label, tip) in [
                (GizmoDrawMode::None, "Sel", "Select (LMB)"),
                (GizmoDrawMode::Move, "G", "Move (G)"),
                (GizmoDrawMode::Rotate, "R", "Rotate (R)"),
                (GizmoDrawMode::Scale, "S", "Scale (S)"),
            ] {
                let btn = egui::Button::new(label)
                    .selected(self.gizmo_mode == mode)
                    .min_size(egui::vec2(32.0, 28.0));
                if ui.add(btn).on_hover_text(tip).clicked() {
                    self.gizmo_mode = mode;
                }
                ui.add_space(4.0);
            }
            ui.separator();
            if ui.button("+").on_hover_text("Add Cube").clicked() {
                self.run_cmd(Command::AddPrimitive {
                    kind: PrimitiveKind::Cube,
                    location: [0.0, 0.0, 1.0],
                });
            }
            if ui
                .button("?")
                .on_hover_text("Command Search (F3)")
                .clicked()
            {
                self.show_search = !self.show_search;
            }
        });
    }

    fn draw_sidebar(&mut self, ui: &mut egui::Ui) {
        ui.heading("Outliner");
        let mut clicked_obj: Option<Handle<Object>> = None;
        let mut toggle_vis: Option<(Handle<Object>, bool)> = None;
        let mut delete_obj: Option<Handle<Object>> = None;

        egui::ScrollArea::vertical()
            .id_salt("outliner_scroll")
            .max_height(200.0)
            .show(ui, |ui| {
                for (id, obj) in self.scene.objects.iter() {
                    let selected = self.scene.selection.contains(&id);
                    ui.horizontal(|ui| {
                        let vis_txt = if obj.visible { "O" } else { "-" };
                        if ui.small_button(vis_txt).clicked() {
                            toggle_vis = Some((id, !obj.visible));
                        }
                        let icon = match obj.kind {
                            ObjectKind::Mesh { .. } => "[M]",
                            ObjectKind::Light(_) => "[L]",
                            ObjectKind::Camera(_) => "[C]",
                            ObjectKind::Empty => "[E]",
                        };
                        if ui
                            .selectable_label(selected, format!("{icon} {}", obj.name))
                            .clicked()
                        {
                            clicked_obj = Some(id);
                        }
                        if ui.small_button("x").on_hover_text("Delete").clicked() {
                            delete_obj = Some(id);
                        }
                    });
                }
            });

        if let Some(id) = clicked_obj {
            self.run_cmd(Command::SelectObjects {
                targets: vec![id],
                active: Some(id),
            });
        }
        if let Some((id, visible)) = toggle_vis {
            self.run_cmd(Command::SetVisibility {
                target: id,
                visible,
            });
        }
        if let Some(id) = delete_obj {
            self.run_cmd(Command::DeleteObjects { targets: vec![id] });
        }

        ui.separator();
        ui.heading("Properties");
        self.draw_inspector(ui);

        if self.show_history {
            ui.separator();
            ui.heading("History");
            if let Some(diff) = &self.undo.last_diff {
                ui.small(format!("Last diff: {}", diff.summary()));
            }
            egui::ScrollArea::vertical()
                .id_salt("history_scroll")
                .max_height(130.0)
                .show(ui, |ui| {
                    for label in self.undo.labels_newest_first() {
                        ui.label(format!("• {label}"));
                    }
                });
        }
    }

    fn draw_inspector(&mut self, ui: &mut egui::Ui) {
        let Some(active) = self.scene.active_object else {
            ui.label("No object selected.");
            return;
        };
        let Some(obj_copy) = self.scene.objects.get(active).cloned() else {
            ui.label("Selection invalid.");
            return;
        };

        let mut name = obj_copy.name.clone();
        ui.horizontal(|ui| {
            ui.label("Name:");
            let resp = ui.text_edit_singleline(&mut name);
            if resp.lost_focus() && name.trim() != obj_copy.name {
                self.run_cmd(Command::RenameObject {
                    target: active,
                    name,
                });
            }
        });

        ui.add_space(4.0);
        ui.strong("Transform");
        let mut t = obj_copy.transform.translation;
        let mut e = obj_copy.transform.euler_degrees();
        let mut s = obj_copy.transform.scale;
        let mut any_dragging = false;
        let mut any_stopped = false;
        let mut changed = false;

        ui.horizontal(|ui| {
            ui.label("Loc");
            for v in [&mut t.x, &mut t.y, &mut t.z] {
                let r = ui.add(egui::DragValue::new(v).speed(0.05));
                changed |= r.changed();
                any_dragging |= r.dragged();
                any_stopped |= r.drag_stopped();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Rot");
            for v in [&mut e.x, &mut e.y, &mut e.z] {
                let r = ui.add(egui::DragValue::new(v).speed(0.5).suffix("°"));
                changed |= r.changed();
                any_dragging |= r.dragged();
                any_stopped |= r.drag_stopped();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Scl");
            for v in [&mut s.x, &mut s.y, &mut s.z] {
                let r = ui.add(egui::DragValue::new(v).speed(0.02));
                changed |= r.changed();
                any_dragging |= r.dragged();
                any_stopped |= r.drag_stopped();
            }
        });

        if changed {
            if self.inspector_snapshot.is_none() {
                self.inspector_snapshot =
                    Some(SceneSnapshot::capture(&self.scene, "Edit Transform"));
            }
            if let Some(obj) = self.scene.objects.get_mut(active) {
                obj.transform.translation = t;
                obj.transform.set_euler_degrees(e);
                obj.transform.scale = s;
                obj.transform.sanitize();
                self.scene_dirty_for_gpu = true;
            }
        }
        if (any_stopped || (!any_dragging && changed))
            && let Some(snap) = self.inspector_snapshot.take()
        {
            self.undo.commit_snapshot(snap, &self.scene);
        }

        if let ObjectKind::Mesh { mesh, material } = obj_copy.kind {
            if let Some(m) = self.scene.meshes.get(mesh) {
                ui.add_space(4.0);
                ui.small(format!(
                    "Mesh: {} verts · {} tris",
                    m.vertex_count(),
                    m.triangle_count()
                ));
            }
            if let Some(mat) = self.scene.materials.get(material).cloned() {
                ui.add_space(6.0);
                ui.strong("Material");
                let mut edited: Material = mat;
                let mut mat_changed = false;
                ui.horizontal(|ui| {
                    ui.label("Color");
                    mat_changed |= ui
                        .color_edit_button_rgba_unmultiplied(&mut edited.base_color)
                        .changed();
                });
                mat_changed |= ui
                    .add(egui::Slider::new(&mut edited.metallic, 0.0..=1.0).text("Metallic"))
                    .changed();
                mat_changed |= ui
                    .add(egui::Slider::new(&mut edited.roughness, 0.05..=1.0).text("Roughness"))
                    .changed();
                if mat_changed {
                    self.run_cmd(Command::SetMaterial {
                        target: material,
                        material: edited,
                    });
                }
            }
        }
    }

    fn draw_viewport(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());

        // Camera orbit / pan / zoom & LMB picking.
        if response.dragged_by(egui::PointerButton::Middle)
            || (response.dragged_by(egui::PointerButton::Primary) && ui.input(|i| i.modifiers.alt))
        {
            let delta = response.drag_delta();
            if ui.input(|i| i.modifiers.shift) {
                self.camera.pan(delta.x, delta.y);
            } else {
                self.camera.orbit(-delta.x * 0.008, delta.y * 0.008);
            }
        } else if response.dragged_by(egui::PointerButton::Secondary) {
            let delta = response.drag_delta();
            self.camera.orbit(-delta.x * 0.008, delta.y * 0.008);
        }

        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.01 {
                self.camera.zoom(scroll * 0.02);
            }
        }

        if response.clicked_by(egui::PointerButton::Primary)
            && self.modal_tf.is_none()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let nx = ((pos.x - rect.left()) / rect.width().max(1.0)) * 2.0 - 1.0;
            let ny = 1.0 - ((pos.y - rect.top()) / rect.height().max(1.0)) * 2.0;
            let aspect = rect.width() / rect.height().max(1.0);
            let ray = self.camera.ray_from_ndc(nx, ny, aspect);
            if let Some(hit) = self.scene.pick_object(ray) {
                self.run_cmd(Command::SelectObjects {
                    targets: vec![hit],
                    active: Some(hit),
                });
            } else if !self.scene.selection.is_empty() {
                self.run_cmd(Command::SelectObjects {
                    targets: Vec::new(),
                    active: None,
                });
            }
        }

        if self.scene_dirty_for_gpu {
            self.scene_arc_cache = Arc::new(self.scene.clone());
            self.scene_dirty_for_gpu = false;
        }

        let gizmo_origin = self
            .scene
            .active_object
            .map(|id| self.scene.world_matrix(id).transform_point3(Vec3::ZERO));

        let options = RenderOptions {
            shade_mode: self.shade_mode,
            show_grid: self.show_grid,
            show_selection_wire: true,
            gizmo_mode: self.gizmo_mode,
            gizmo_origin,
            gizmo_scale: (self.camera.distance * 0.16).clamp(0.4, 4.0),
            clear_color: [0.024, 0.027, 0.034, 1.0],
        };

        let cb = egui_wgpu::Callback::new_paint_callback(
            rect,
            ViewportCallback {
                scene: Arc::clone(&self.scene_arc_cache),
                camera: self.camera,
                options,
                stats_out: Arc::clone(&self.viewport_stats),
            },
        );
        ui.painter().add(cb);

        // Top-left floating shade bar + telemetry HUD.
        let overlay_pos = rect.left_top() + egui::vec2(10.0, 8.0);
        egui::Area::new(egui::Id::unique("viewport_overlay"))
            .fixed_pos(overlay_pos)
            .interactable(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(egui::Color32::from_rgba_unmultiplied(20, 22, 26, 210))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for mode in ShadeMode::ALL {
                                if ui
                                    .selectable_label(self.shade_mode == *mode, mode.label())
                                    .clicked()
                                {
                                    self.shade_mode = *mode;
                                }
                            }
                        });
                        if self.show_hud {
                            let (draws, tris, draw_ms) =
                                self.viewport_stats.lock().map(|g| *g).unwrap_or((0, 0, 0.0));
                            ui.small(format!(
                                "{}  |  {tris} tris  |  {draws} draws  |  {draw_ms:.2} ms  |  RAM {:.1} MB  |  Frames: {}",
                                self.telemetry.adapter_label,
                                self.last_rss_mb,
                                self.telemetry.total_frames
                            ));
                        }
                    });
            });
    }

    fn draw_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(mode) = self.file_dialog {
            let title = match mode {
                FileDialogMode::Open => "Open .anvil Scene",
                FileDialogMode::Save => "Save .anvil Scene",
            };
            let mut open = true;
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label("File path:");
                    ui.text_edit_singleline(&mut self.file_path_buf);
                    ui.horizontal(|ui| {
                        let ok_lbl = if mode == FileDialogMode::Open {
                            "Open"
                        } else {
                            "Save"
                        };
                        if ui.button(ok_lbl).clicked() {
                            let p = self.file_path_buf.trim().to_string();
                            match mode {
                                FileDialogMode::Open => match Scene::load_from_file(&p) {
                                    Ok(s) => {
                                        self.scene = s;
                                        self.undo.clear();
                                        self.current_file = Some(p.clone());
                                        self.scene_dirty_for_gpu = true;
                                        self.status_msg = format!("Opened {p}");
                                    }
                                    Err(e) => self.status_msg = format!("Open error: {e}"),
                                },
                                FileDialogMode::Save => match self.scene.save_to_file(&p) {
                                    Ok(()) => {
                                        self.current_file = Some(p.clone());
                                        self.status_msg = format!("Saved {p}");
                                    }
                                    Err(e) => self.status_msg = format!("Save error: {e}"),
                                },
                            }
                            self.file_dialog = None;
                        }
                        if ui.button("Cancel").clicked() {
                            self.file_dialog = None;
                        }
                    });
                });
            if !open {
                self.file_dialog = None;
            }
        }

        if self.show_search {
            let mut open = true;
            egui::Window::new("Command Search (F3)")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 60.0))
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.text_edit_singleline(&mut self.search_query);
                    let q = self.search_query.to_ascii_lowercase();
                    for kind in PrimitiveKind::ALL {
                        let lbl = format!("Add {}", kind.display_name());
                        if (q.is_empty() || lbl.to_ascii_lowercase().contains(&q))
                            && ui.button(&lbl).clicked()
                        {
                            self.run_cmd(Command::AddPrimitive {
                                kind: *kind,
                                location: [0.0, 0.0, 1.0],
                            });
                            self.show_search = false;
                        }
                    }
                    for mode in ShadeMode::ALL {
                        let lbl = format!("Shade: {}", mode.label());
                        if (q.is_empty() || lbl.to_ascii_lowercase().contains(&q))
                            && ui.button(&lbl).clicked()
                        {
                            self.shade_mode = *mode;
                            self.show_search = false;
                        }
                    }
                });
            if !open {
                self.show_search = false;
            }
        }
    }
}

impl eframe::App for AnvilApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let frame_start = Instant::now();
        let ctx = ui.ctx().clone();

        self.handle_global_shortcuts(&ctx);
        self.update_modal_transform(&ctx);

        // Refresh RSS at most once per second (never per frame).
        if self.last_rss_sample.elapsed().as_secs_f32() >= 1.0 {
            self.last_rss_mb = process_rss_mb();
            self.last_rss_sample = Instant::now();
        }

        egui::Panel::top("top_menu").show(ui, |ui| self.draw_top_menu(ui));
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.small(&self.status_msg);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(
                        "MMB Orbit · Shift+MMB Pan · Scroll Zoom · G/R/S · Ctrl+Z Undo · F3 Search",
                    );
                });
            });
        });
        egui::Panel::left("tool_strip")
            .resizable(false)
            .exact_size(46.0)
            .show(ui, |ui| self.draw_tool_strip(ui));
        egui::Panel::right("sidebar")
            .default_size(270.0)
            .min_size(210.0)
            .show(ui, |ui| self.draw_sidebar(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.draw_viewport(ui));

        self.draw_dialogs(&ctx);

        self.telemetry.mark_frame_rendered(frame_start.elapsed());
        if self.telemetry.total_frames == 1
            && let Some(ms) = self.telemetry.first_frame_ms()
        {
            println!(
                "Anvil3D first frame in {ms:.1} ms | GPU: {} | RSS: {:.1} MB",
                self.telemetry.adapter_label, self.last_rss_mb
            );
        }
    }
}
