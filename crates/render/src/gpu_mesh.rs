//! Lazy GPU mesh cache keyed by generational handle + version.

use anvil3d_core::{Handle, MeshData, Scene};
use std::collections::{HashMap, HashSet};
use wgpu::util::DeviceExt;

pub struct GpuMesh {
    pub scene_uid: u64,
    pub version: u64,
    pub vertex_buf: wgpu::Buffer,
    pub index_buf: wgpu::Buffer,
    pub wire_buf: wgpu::Buffer,
    pub index_count: u32,
    pub wire_count: u32,
}

pub struct GpuMeshCache {
    meshes: HashMap<Handle<MeshData>, GpuMesh>,
}

impl Default for GpuMeshCache {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuMeshCache {
    pub fn new() -> Self {
        Self {
            meshes: HashMap::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.meshes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.meshes.is_empty()
    }

    /// Synchronizes only added, modified, or deleted meshes to GPU memory.
    pub fn sync(&mut self, device: &wgpu::Device, scene: &Scene) {
        let mut live = HashSet::with_capacity(scene.meshes.len());
        for (handle, version, data) in scene.meshes.iter_versioned() {
            live.insert(handle);
            let up_to_date = self
                .meshes
                .get(&handle)
                .is_some_and(|gm| gm.scene_uid == scene.uid && gm.version == version);
            if up_to_date || data.vertices.is_empty() || data.indices.is_empty() {
                continue;
            }
            let vertex_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("anvil3d_mesh_vb"),
                contents: bytemuck::cast_slice(&data.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let index_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("anvil3d_mesh_ib"),
                contents: bytemuck::cast_slice(&data.indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            let wire_slice: &[u32] = if data.wire_indices.is_empty() {
                &data.indices[..2]
            } else {
                &data.wire_indices
            };
            let wire_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("anvil3d_mesh_wire_ib"),
                contents: bytemuck::cast_slice(wire_slice),
                usage: wgpu::BufferUsages::INDEX,
            });
            self.meshes.insert(
                handle,
                GpuMesh {
                    scene_uid: scene.uid,
                    version,
                    vertex_buf,
                    index_buf,
                    wire_buf,
                    index_count: data.indices.len() as u32,
                    wire_count: if data.wire_indices.is_empty() {
                        0
                    } else {
                        data.wire_indices.len() as u32
                    },
                },
            );
        }
        self.meshes.retain(|h, _| live.contains(h));
    }

    pub fn get(&self, handle: Handle<MeshData>) -> Option<&GpuMesh> {
        self.meshes.get(&handle)
    }
}
