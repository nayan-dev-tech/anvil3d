//! `anvil3d-render`: Downlevel-first `wgpu` renderer (Intel HD 4000 / OpenGL 4.0 WGL compatible)
//! with headless readback support for tests, benchmarks, and Milestone 4 MCP `look`.

pub mod gpu_mesh;
pub mod renderer;

pub use renderer::{
    DEFAULT_DEPTH_FORMAT, FrameInput, FrameStats, GizmoDrawMode, HeadlessContext, RenderError,
    RenderOptions, Renderer,
};
