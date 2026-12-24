//! Downlevel-first `wgpu` 30 scene renderer + headless readback path.

use crate::gpu_mesh::GpuMeshCache;
use anvil3d_core::{ObjectKind, OrbitCamera, Scene, ShadeMode};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use thiserror::Error;
use wgpu::util::DeviceExt;

pub const DEFAULT_DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
const MAX_DYNAMIC_OBJECTS: usize = 512;
const OBJ_UNIFORM_ALIGN: u64 = 256;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("no compatible GPU adapter found")]
    NoAdapter,

    #[error("failed to request GPU device: {0}")]
    DeviceRequest(String),

    #[error("buffer map failed")]
    BufferMap,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    ambient_sky: [f32; 4],
    ambient_ground: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ObjectUniforms {
    model: [[f32; 4]; 4],
    normal_mat: [[f32; 4]; 4],
    base_color: [f32; 4],
    params: [f32; 4],
    emission: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct LineVertex {
    position: [f32; 3],
    color: [f32; 4],
}

/// Active transform gizmo mode for viewport rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GizmoDrawMode {
    #[default]
    None,
    Move,
    Rotate,
    Scale,
}

/// Per-frame draw options.
#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    pub shade_mode: ShadeMode,
    pub show_grid: bool,
    pub show_selection_wire: bool,
    pub gizmo_mode: GizmoDrawMode,
    pub gizmo_origin: Option<Vec3>,
    pub gizmo_scale: f32,
    pub clear_color: [f64; 4],
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            shade_mode: ShadeMode::RenderedPbr,
            show_grid: true,
            show_selection_wire: true,
            gizmo_mode: GizmoDrawMode::Move,
            gizmo_origin: None,
            gizmo_scale: 1.0,
            // Linear RGB (~[43, 46, 52] after sRGB encoding — calm dark studio slate).
            clear_color: [0.024, 0.027, 0.034, 1.0],
        }
    }
}

/// Per-frame draw target and view inputs.
pub struct FrameInput<'a> {
    pub width: u32,
    pub height: u32,
    pub scene: &'a Scene,
    pub camera: &'a OrbitCamera,
    pub options: RenderOptions,
}

/// Stats returned from each frame submission.
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameStats {
    pub draw_calls: u32,
    pub triangles: u64,
}

struct DrawItem {
    mesh_handle: anvil3d_core::Handle<anvil3d_core::MeshData>,
    uniform_offset: u32,
    wire_uniform_offset: u32,
    selected: bool,
}

/// Shared scene renderer usable both inside `eframe`/`egui_wgpu` and headless.
pub struct Renderer {
    target_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    frame_buf: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    obj_buf: wgpu::Buffer,
    obj_bind_group: wgpu::BindGroup,
    obj_capacity: usize,
    obj_stride: u64,
    obj_staging: Vec<u8>,
    mesh_pipeline: wgpu::RenderPipeline,
    mesh_double_sided_pipeline: wgpu::RenderPipeline,
    wire_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    gizmo_line_pipeline: wgpu::RenderPipeline,
    grid_vb: wgpu::Buffer,
    grid_vert_count: u32,
    gizmo_vb: wgpu::Buffer,
    gizmo_vert_count: u32,
    gizmo_capacity: usize,
    depth_view: Option<wgpu::TextureView>,
    depth_size: (u32, u32),
    cache: GpuMeshCache,
    draw_items: Vec<DrawItem>,
}

impl Renderer {
    /// Returns the preferred backend mask respecting an optional CLI override.
    pub fn select_backends(preference: Option<&str>) -> wgpu::Backends {
        match preference.map(str::to_ascii_lowercase).as_deref() {
            Some("gl") | Some("opengl") => wgpu::Backends::GL,
            Some("dx12") | Some("d3d12") => wgpu::Backends::DX12,
            Some("vulkan") | Some("vk") => wgpu::Backends::VULKAN,
            Some("metal") => wgpu::Backends::METAL,
            _ => wgpu::Backends::PRIMARY | wgpu::Backends::GL,
        }
    }

    /// Creates a new renderer attached to an existing `wgpu` device, color format, and depth format.
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        let min_align = device.limits().min_uniform_buffer_offset_alignment as u64;
        let obj_size = std::mem::size_of::<ObjectUniforms>() as u64;
        let obj_stride = align_up(obj_size.max(OBJ_UNIFORM_ALIGN), min_align.max(1));

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("anvil3d_main_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("anvil3d_frame_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let obj_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("anvil3d_obj_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(obj_size),
                },
                count: None,
            }],
        });

        let frame_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("anvil3d_frame_ub"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let frame_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("anvil3d_frame_bg"),
            layout: &frame_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_buf.as_entire_binding(),
            }],
        });

        let obj_capacity = MAX_DYNAMIC_OBJECTS;
        let obj_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("anvil3d_obj_ub"),
            size: obj_stride * obj_capacity as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let obj_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("anvil3d_obj_bg"),
            layout: &obj_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &obj_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(obj_size),
                }),
            }],
        });

        let mesh_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("anvil3d_mesh_layout"),
            bind_group_layouts: &[Some(&frame_bgl), Some(&obj_bgl)],
            immediate_size: 0,
        });

        let line_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("anvil3d_line_layout"),
            bind_group_layouts: &[Some(&frame_bgl)],
            immediate_size: 0,
        });

        let mesh_vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<anvil3d_core::Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        };

        let line_vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LineVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        };

        let color_target = [Some(wgpu::ColorTargetState {
            format: target_format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];

        let mesh_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("anvil3d_mesh_pipe"),
            layout: Some(&mesh_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_mesh"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(mesh_vbl.clone())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_mesh"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &color_target,
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let mesh_double_sided_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("anvil3d_mesh_ds_pipe"),
                layout: Some(&mesh_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_mesh"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(mesh_vbl.clone())],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_mesh"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &color_target,
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..wgpu::PrimitiveState::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth_format,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });

        let wire_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("anvil3d_wire_pipe"),
            layout: Some(&mesh_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_mesh_wire"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(mesh_vbl)],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_line"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &color_target,
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..wgpu::PrimitiveState::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("anvil3d_line_pipe"),
            layout: Some(&line_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_line"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(line_vbl.clone())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_line"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &color_target,
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..wgpu::PrimitiveState::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let gizmo_line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("anvil3d_gizmo_pipe"),
            layout: Some(&line_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_line"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(line_vbl)],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_line"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &color_target,
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..wgpu::PrimitiveState::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let grid_verts = build_grid_vertices(20, 1.0);
        let grid_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("anvil3d_grid_vb"),
            contents: bytemuck::cast_slice(&grid_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let gizmo_capacity = 512usize;
        let gizmo_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("anvil3d_gizmo_vb"),
            size: (gizmo_capacity * std::mem::size_of::<LineVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            target_format,
            depth_format,
            frame_buf,
            frame_bind_group,
            obj_buf,
            obj_bind_group,
            obj_capacity,
            obj_stride,
            obj_staging: Vec::with_capacity((obj_stride * 64) as usize),
            mesh_pipeline,
            mesh_double_sided_pipeline,
            wire_pipeline,
            line_pipeline,
            gizmo_line_pipeline,
            grid_vb,
            grid_vert_count: grid_verts.len() as u32,
            gizmo_vb,
            gizmo_vert_count: 0,
            gizmo_capacity,
            depth_view: None,
            depth_size: (0, 0),
            cache: GpuMeshCache::new(),
            draw_items: Vec::with_capacity(64),
        }
    }

    pub fn target_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// Uploads dirty meshes, frame uniforms, dynamic object uniforms, and gizmo lines.
    /// Called once before the render pass begins (works identically in `egui_wgpu` `prepare()`
    /// and headless rendering!).
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_in: FrameInput<'_>,
    ) {
        let width = frame_in.width;
        let height = frame_in.height;
        let scene = frame_in.scene;
        let camera = frame_in.camera;
        let options = frame_in.options;
        self.ensure_depth(device, width.max(1), height.max(1));
        self.cache.sync(device, scene);

        let aspect = width.max(1) as f32 / height.max(1) as f32;
        let (sun_dir, sun_color, sun_intensity) = scene.primary_sun();
        let frame = FrameUniforms {
            view_proj: camera.view_proj(aspect).to_cols_array_2d(),
            camera_pos: camera.eye().extend(1.0).to_array(),
            sun_dir: sun_dir.extend(0.0).to_array(),
            sun_color: [sun_color[0], sun_color[1], sun_color[2], sun_intensity],
            ambient_sky: [
                scene.ambient_sky[0],
                scene.ambient_sky[1],
                scene.ambient_sky[2],
                options.shade_mode.shader_id() as f32,
            ],
            ambient_ground: [
                scene.ambient_ground[0],
                scene.ambient_ground[1],
                scene.ambient_ground[2],
                0.0,
            ],
        };
        queue.write_buffer(&self.frame_buf, 0, bytemuck::bytes_of(&frame));

        self.draw_items.clear();
        self.obj_staging.clear();

        let stride = self.obj_stride as usize;
        let mut slot_count = 0usize;

        for (obj_id, obj) in scene.objects.iter() {
            if !scene.is_effectively_visible(obj_id) {
                continue;
            }
            let ObjectKind::Mesh { mesh, material } = obj.kind else {
                continue;
            };
            if self.cache.get(mesh).is_none() {
                continue;
            }
            let mat = scene.materials.get(material);
            let model = scene.world_matrix(obj_id);
            let normal_mat = model.inverse().transpose();
            let selected = scene.selection.contains(&obj_id);
            let base_color = mat.map_or([0.76, 0.77, 0.80, 1.0], |m| m.base_color);
            let metallic = mat.map_or(0.0, |m| m.metallic);
            let roughness = mat.map_or(0.45, |m| m.roughness);
            let emission = mat.map_or([0.0, 0.0, 0.0], |m| m.emission);

            let obj_u = ObjectUniforms {
                model: model.to_cols_array_2d(),
                normal_mat: normal_mat.to_cols_array_2d(),
                base_color,
                params: [metallic, roughness, if selected { 1.0 } else { 0.0 }, 0.0],
                emission: [emission[0], emission[1], emission[2], 0.0],
            };
            let wire_color = if selected {
                [1.0, 0.60, 0.16, 0.95]
            } else {
                [0.84, 0.88, 0.94, 0.65]
            };
            let wire_u = ObjectUniforms {
                base_color: wire_color,
                ..obj_u
            };

            let solid_slot = slot_count;
            let wire_slot = slot_count + 1;
            slot_count += 2;

            let needed = slot_count * stride;
            self.obj_staging.resize(needed, 0);
            let b0 = solid_slot * stride;
            let b1 = wire_slot * stride;
            let u_bytes = bytemuck::bytes_of(&obj_u);
            let w_bytes = bytemuck::bytes_of(&wire_u);
            self.obj_staging[b0..b0 + u_bytes.len()].copy_from_slice(u_bytes);
            self.obj_staging[b1..b1 + w_bytes.len()].copy_from_slice(w_bytes);

            self.draw_items.push(DrawItem {
                mesh_handle: mesh,
                uniform_offset: (solid_slot as u64 * self.obj_stride) as u32,
                wire_uniform_offset: (wire_slot as u64 * self.obj_stride) as u32,
                selected,
            });
        }

        if slot_count > self.obj_capacity {
            let new_cap = (slot_count * 2).max(self.obj_capacity * 2);
            self.obj_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("anvil3d_obj_ub"),
                size: self.obj_stride * new_cap as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let obj_bgl = self.mesh_pipeline.get_bind_group_layout(1);
            let obj_size = std::mem::size_of::<ObjectUniforms>() as u64;
            self.obj_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("anvil3d_obj_bg"),
                layout: &obj_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.obj_buf,
                        offset: 0,
                        size: wgpu::BufferSize::new(obj_size),
                    }),
                }],
            });
            self.obj_capacity = new_cap;
        }

        if !self.obj_staging.is_empty() {
            queue.write_buffer(&self.obj_buf, 0, &self.obj_staging);
        }

        // Update transform gizmo line vertices if active.
        if let Some(origin) = options.gizmo_origin
            && options.gizmo_mode != GizmoDrawMode::None
        {
            let verts = build_gizmo_vertices(origin, options.gizmo_scale, options.gizmo_mode);
            let count = verts.len().min(self.gizmo_capacity);
            queue.write_buffer(&self.gizmo_vb, 0, bytemuck::cast_slice(&verts[..count]));
            self.gizmo_vert_count = count as u32;
        } else {
            self.gizmo_vert_count = 0;
        }
    }

    /// Encodes draw commands into an active `wgpu::RenderPass` (used by `egui_wgpu` paint callback).
    pub fn draw_into_pass(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        options: RenderOptions,
    ) -> FrameStats {
        let mut stats = FrameStats::default();
        pass.set_bind_group(0, &self.frame_bind_group, &[]);

        if options.show_grid {
            pass.set_pipeline(&self.line_pipeline);
            pass.set_vertex_buffer(0, self.grid_vb.slice(..));
            pass.draw(0..self.grid_vert_count, 0..1);
            stats.draw_calls += 1;
        }

        let draw_solid = options.shade_mode != ShadeMode::Wireframe;
        if draw_solid {
            let mesh_pipe = if options.shade_mode == ShadeMode::FaceOrientation {
                &self.mesh_double_sided_pipeline
            } else {
                &self.mesh_pipeline
            };
            pass.set_pipeline(mesh_pipe);
            for item in &self.draw_items {
                let Some(gm) = self.cache.get(item.mesh_handle) else {
                    continue;
                };
                pass.set_bind_group(1, &self.obj_bind_group, &[item.uniform_offset]);
                pass.set_vertex_buffer(0, gm.vertex_buf.slice(..));
                pass.set_index_buffer(gm.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..gm.index_count, 0, 0..1);
                stats.draw_calls += 1;
                stats.triangles += (gm.index_count / 3) as u64;
            }
        }

        // Wireframe pass: all meshes in Wireframe mode, or selected meshes as highlight overlay.
        pass.set_pipeline(&self.wire_pipeline);
        for item in &self.draw_items {
            let want_wire = options.shade_mode == ShadeMode::Wireframe
                || (options.show_selection_wire && item.selected);
            if !want_wire {
                continue;
            }
            let Some(gm) = self.cache.get(item.mesh_handle) else {
                continue;
            };
            if gm.wire_count == 0 {
                continue;
            }
            pass.set_bind_group(1, &self.obj_bind_group, &[item.wire_uniform_offset]);
            pass.set_vertex_buffer(0, gm.vertex_buf.slice(..));
            pass.set_index_buffer(gm.wire_buf.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..gm.wire_count, 0, 0..1);
            stats.draw_calls += 1;
        }

        // Transform gizmo drawn on top (no depth test).
        if self.gizmo_vert_count > 0 {
            pass.set_pipeline(&self.gizmo_line_pipeline);
            pass.set_vertex_buffer(0, self.gizmo_vb.slice(..));
            pass.draw(0..self.gizmo_vert_count, 0..1);
            stats.draw_calls += 1;
        }

        stats
    }

    /// Renders a full standalone frame into `target_view` (clearing color & depth).
    pub fn render_to_view(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        frame_in: FrameInput<'_>,
    ) -> FrameStats {
        let options = frame_in.options;
        self.prepare(device, queue, frame_in);
        let Some(depth_view) = self.depth_view.as_ref() else {
            return FrameStats::default();
        };

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("anvil3d_frame_enc"),
        });
        let stats = {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("anvil3d_main_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: options.clear_color[0],
                            g: options.clear_color[1],
                            b: options.clear_color[2],
                            a: options.clear_color[3],
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.draw_into_pass(&mut pass, options)
        };
        queue.submit(Some(encoder.finish()));
        stats
    }

    pub fn depth_view(&self) -> Option<&wgpu::TextureView> {
        self.depth_view.as_ref()
    }

    fn ensure_depth(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        if self.depth_size == (width, height) && self.depth_view.is_some() {
            return;
        }
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("anvil3d_depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.depth_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        self.depth_view = Some(tex.create_view(&wgpu::TextureViewDescriptor::default()));
        self.depth_size = (width, height);
    }
}

/// Standalone headless GPU context used by `--bench`, CI tests, and Milestone 4 MCP `look`.
pub struct HeadlessContext {
    pub adapter_info: wgpu::AdapterInfo,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub renderer: Renderer,
    color_tex: wgpu::Texture,
    color_view: wgpu::TextureView,
    width: u32,
    height: u32,
}

impl HeadlessContext {
    pub fn new(width: u32, height: u32, backend_pref: Option<&str>) -> Result<Self, RenderError> {
        let backends = Renderer::select_backends(backend_pref);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|_| RenderError::NoAdapter)?;

        let adapter_info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("anvil3d_headless_device"),
            required_features: wgpu::Features::empty(),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| RenderError::DeviceRequest(e.to_string()))?;

        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let renderer = Renderer::new(&device, format, DEFAULT_DEPTH_FORMAT);
        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("anvil3d_headless_color"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());

        Ok(Self {
            adapter_info,
            device,
            queue,
            renderer,
            color_tex,
            color_view,
            width: width.max(1),
            height: height.max(1),
        })
    }

    pub fn render(
        &mut self,
        scene: &Scene,
        camera: &OrbitCamera,
        options: RenderOptions,
    ) -> FrameStats {
        let stats = self.renderer.render_to_view(
            &self.device,
            &self.queue,
            &self.color_view,
            FrameInput {
                width: self.width,
                height: self.height,
                scene,
                camera,
                options,
            },
        );
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        stats
    }

    /// Reads back the rendered frame as tightly packed RGBA8 pixels.
    pub fn readback_rgba(&self) -> Result<Vec<u8>, RenderError> {
        let bpp = 4u32;
        let unpadded = self.width * bpp;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("anvil3d_readback"),
            size: padded as u64 * self.height as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("anvil3d_readback_enc"),
            });
        encoder.copy_texture_to_buffer(
            self.color_tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        rx.recv()
            .map_err(|_| RenderError::BufferMap)?
            .map_err(|_| RenderError::BufferMap)?;

        let data = slice
            .get_mapped_range()
            .map_err(|_| RenderError::BufferMap)?;
        let mut out = Vec::with_capacity((unpadded * self.height) as usize);
        for row in 0..self.height {
            let start = (row * padded) as usize;
            out.extend_from_slice(&data[start..start + unpadded as usize]);
        }
        drop(data);
        readback.unmap();
        Ok(out)
    }

    pub fn adapter_label(&self) -> String {
        format!(
            "{} ({:?})",
            self.adapter_info.name, self.adapter_info.backend
        )
    }
}

fn align_up(value: u64, align: u64) -> u64 {
    value.div_ceil(align) * align
}

/// Builds a distance-faded XY ground grid with red X, green Y, and blue Z axis lines.
fn build_grid_vertices(half_extent: i32, step: f32) -> Vec<LineVertex> {
    let mut out = Vec::new();
    let max_coord = half_extent as f32 * step;
    for i in -half_extent..=half_extent {
        let p = i as f32 * step;
        let is_major = i % 5 == 0;
        let c = if is_major {
            [0.34, 0.36, 0.40, 0.72]
        } else {
            [0.24, 0.25, 0.28, 0.42]
        };
        if i != 0 {
            out.push(LineVertex {
                position: [-max_coord, p, 0.0],
                color: c,
            });
            out.push(LineVertex {
                position: [max_coord, p, 0.0],
                color: c,
            });
            out.push(LineVertex {
                position: [p, -max_coord, 0.0],
                color: c,
            });
            out.push(LineVertex {
                position: [p, max_coord, 0.0],
                color: c,
            });
        }
    }
    // Primary axes (Blender Z-up convention: X=red, Y=green, Z=blue)
    let x_col = [0.88, 0.26, 0.26, 0.95];
    let y_col = [0.28, 0.80, 0.32, 0.95];
    let z_col = [0.26, 0.54, 0.96, 0.95];
    out.extend_from_slice(&[
        LineVertex {
            position: [-max_coord, 0.0, 0.0],
            color: x_col,
        },
        LineVertex {
            position: [max_coord, 0.0, 0.0],
            color: x_col,
        },
        LineVertex {
            position: [0.0, -max_coord, 0.0],
            color: y_col,
        },
        LineVertex {
            position: [0.0, max_coord, 0.0],
            color: y_col,
        },
        LineVertex {
            position: [0.0, 0.0, 0.0],
            color: z_col,
        },
        LineVertex {
            position: [0.0, 0.0, 4.0],
            color: z_col,
        },
    ]);
    out
}

/// Builds XYZ gizmo line vertices for Move/Rotate/Scale modes.
fn build_gizmo_vertices(origin: Vec3, scale: f32, mode: GizmoDrawMode) -> Vec<LineVertex> {
    let mut out = Vec::new();
    let len = scale.max(0.25);
    let axes = [
        (Vec3::X, [0.95, 0.25, 0.25, 1.0]),
        (Vec3::Y, [0.25, 0.90, 0.35, 1.0]),
        (Vec3::Z, [0.28, 0.58, 1.0, 1.0]),
    ];
    match mode {
        GizmoDrawMode::None => {}
        GizmoDrawMode::Move | GizmoDrawMode::Scale => {
            for (dir, color) in axes {
                let tip = origin + dir * len;
                out.push(LineVertex {
                    position: origin.to_array(),
                    color,
                });
                out.push(LineVertex {
                    position: tip.to_array(),
                    color,
                });
                // Small tip tick/cube indicator for Move/Scale clarity
                let ortho1 = if dir.z.abs() < 0.9 {
                    dir.cross(Vec3::Z).normalize()
                } else {
                    Vec3::X
                };
                let ortho2 = dir.cross(ortho1).normalize();
                let r = len * 0.08;
                let back = if mode == GizmoDrawMode::Move {
                    tip - dir * (r * 2.0)
                } else {
                    tip
                };
                for side in [ortho1, -ortho1, ortho2, -ortho2] {
                    out.push(LineVertex {
                        position: tip.to_array(),
                        color,
                    });
                    out.push(LineVertex {
                        position: (back + side * r).to_array(),
                        color,
                    });
                }
            }
        }
        GizmoDrawMode::Rotate => {
            let segs = 32usize;
            for (axis, color) in axes {
                let u = if axis.z.abs() < 0.9 {
                    axis.cross(Vec3::Z).normalize()
                } else {
                    Vec3::X
                };
                let v = axis.cross(u).normalize();
                for i in 0..segs {
                    let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
                    let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
                    let p0 = origin + (u * a0.cos() + v * a0.sin()) * (len * 0.9);
                    let p1 = origin + (u * a1.cos() + v * a1.sin()) * (len * 0.9);
                    out.push(LineVertex {
                        position: p0.to_array(),
                        color,
                    });
                    out.push(LineVertex {
                        position: p1.to_array(),
                        color,
                    });
                }
            }
        }
    }
    out
}

/// Checks if a matrix is finite before submitting to shaders (unused helper kept for future tests).
#[allow(dead_code)]
fn _mat_finite(m: Mat4) -> bool {
    m.is_finite()
}
